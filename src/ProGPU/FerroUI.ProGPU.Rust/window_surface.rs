//! Direct GPU swapchain presentation for Linux (X11 `XID`), Windows (`HWND`), and Android
//! (`SurfaceView` / `ANativeWindow*`) using `wgpu 31`'s native surface creation, avoiding
//! per-frame CPU framebuffer readback.

use crate::device::{ProGpuEngine, TargetFormat};
use crate::drawing_context::ProGpuDrawingContext;
use crate::gpu::Gpu;
use crate::notes;
use crate::scene::SceneBuilder;
use ferroui_base::platform::surfaces::IPlatformRenderSurface;
use ferroui_base::platform::{
    IDrawingContextImpl, IRenderTarget, PlatformRenderTargetState,
    RenderTargetDrawingContextProperties, RenderTargetError, RenderTargetProperties,
    RenderTargetSceneInfo,
};
use ferroui_base::{PixelSize, RenderTargetCorruptedError, RenderTargetNotReadyError};
use ferroui_controls::platform::INativePlatformHandleSurface;
use std::any::TypeId;
use std::cell::{Cell, RefCell};
#[cfg(any(windows, target_os = "android"))]
use std::num::NonZeroIsize;
#[cfg(any(target_os = "linux", target_os = "android"))]
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::Arc;

#[cfg(target_os = "linux")]
const WINDOW_HANDLE_DESCRIPTOR: &str = "XID";
#[cfg(windows)]
const WINDOW_HANDLE_DESCRIPTOR: &str = "HWND";
#[cfg(target_os = "android")]
const WINDOW_HANDLE_DESCRIPTOR: &str = "SurfaceView";

fn native_handle(
    surface: &dyn IPlatformRenderSurface,
) -> Option<Rc<dyn INativePlatformHandleSurface>> {
    let kind = surface.try_get_surface_kind(TypeId::of::<dyn INativePlatformHandleSurface>())?;
    let handle = kind
        .downcast_ref::<Rc<dyn INativePlatformHandleSurface>>()?
        .clone();
    (handle.handle_descriptor() == Some(WINDOW_HANDLE_DESCRIPTOR) && handle.handle() != 0)
        .then_some(handle)
}

pub(crate) fn has_window(surfaces: &[Arc<dyn IPlatformRenderSurface>]) -> bool {
    surfaces.iter().any(|surface| native_handle(&**surface).is_some())
}

fn scene_fits_window(scene: PixelSize, window: PixelSize) -> bool {
    (scene.width - window.width).abs() <= 1 && (scene.height - window.height).abs() <= 1
}

#[cfg(target_os = "linux")]
pub(crate) struct WindowDisplay {
    xlib: x11_dl::xlib::Xlib,
    display: NonNull<x11_dl::xlib::Display>,
}

#[cfg(target_os = "linux")]
impl WindowDisplay {
    pub(crate) fn open() -> Option<Rc<Self>> {
        let xlib = match x11_dl::xlib::Xlib::open() {
            Ok(xlib) => xlib,
            Err(error) => {
                notes::note_once(
                    "no-x11",
                    &format!("libX11 was not loaded, windows are read back: {error}"),
                );
                return None;
            }
        };
        // SAFETY: null opens the environment's X display; closed once in Drop after surfaces drop.
        let display = NonNull::new(unsafe { (xlib.XOpenDisplay)(std::ptr::null()) });
        match display {
            Some(display) => Some(Rc::new(Self { xlib, display })),
            None => {
                notes::note_once(
                    "no-x11",
                    "the X server refused a connection, windows are read back",
                );
                None
            }
        }
    }

    fn raw_handles(
        &self,
        handle: &dyn INativePlatformHandleSurface,
    ) -> Option<(wgpu::rwh::RawDisplayHandle, wgpu::rwh::RawWindowHandle)> {
        let mut display_handle = wgpu::rwh::XlibDisplayHandle::new(Some(self.display.cast()), 0);
        let _ = &mut display_handle;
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
        // SAFETY: opened by `open()` and closed once after all surfaces referencing it drop.
        unsafe { (self.xlib.XCloseDisplay)(self.display.as_ptr()) };
    }
}

#[cfg(windows)]
pub(crate) struct WindowDisplay;

#[cfg(windows)]
impl WindowDisplay {
    pub(crate) fn open() -> Option<Rc<Self>> {
        Some(Rc::new(Self))
    }

    fn raw_handles(
        &self,
        handle: &dyn INativePlatformHandleSurface,
    ) -> Option<(wgpu::rwh::RawDisplayHandle, wgpu::rwh::RawWindowHandle)> {
        let hwnd = NonZeroIsize::new(handle.handle())?;
        let window_handle = wgpu::rwh::Win32WindowHandle::new(hwnd);
        Some((
            wgpu::rwh::RawDisplayHandle::Windows(wgpu::rwh::WindowsDisplayHandle::new()),
            wgpu::rwh::RawWindowHandle::Win32(window_handle),
        ))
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

fn choose_configuration(
    surface: &wgpu::Surface<'static>,
    adapter: &wgpu::Adapter,
    width: u32,
    height: u32,
) -> Option<wgpu::SurfaceConfiguration> {
    let capabilities = surface.get_capabilities(adapter);
    let format = [wgpu::TextureFormat::Bgra8Unorm, wgpu::TextureFormat::Rgba8Unorm]
        .into_iter()
        .find(|format| capabilities.formats.contains(format))?;
    let present_mode = if capabilities.present_modes.contains(&wgpu::PresentMode::Mailbox) {
        wgpu::PresentMode::Mailbox
    } else {
        wgpu::PresentMode::Fifo
    };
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
    let mut config = surface.get_default_config(adapter, width.max(1), height.max(1))?;
    config.usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
    config.format = format;
    config.present_mode = present_mode;
    config.desired_maximum_frame_latency = 2;
    config.alpha_mode = alpha_mode;
    config.view_formats = vec![];
    Some(config)
}

struct SwapChain {
    surface: wgpu::Surface<'static>,
    window_handle: isize,
    config: Option<wgpu::SurfaceConfiguration>,
    engine: Option<(wgpu::TextureFormat, Rc<ProGpuEngine>)>,
    reconfigure: bool,
}

struct WindowState {
    gpu: Rc<Gpu>,
    display: Rc<WindowDisplay>,
    swap_chain: RefCell<Option<SwapChain>>,
    disposed: Cell<bool>,
}

impl WindowState {
    fn create_surface(
        &self,
        handle: &dyn INativePlatformHandleSurface,
    ) -> Option<wgpu::Surface<'static>> {
        let (raw_display_handle, raw_window_handle) = self.display.raw_handles(handle)?;
        // SAFETY: the window/surface handle outlives the render target (or triggers recreate when
        // `handle.handle()` changes), and `WindowDisplay` outlives `SwapChain` via `WindowState`.
        match unsafe {
            self.gpu.device().instance().create_surface_unsafe(
                wgpu::SurfaceTargetUnsafe::RawHandle {
                    raw_display_handle: Some(raw_display_handle),
                    raw_window_handle,
                },
            )
        } {
            Ok(surface) => Some(surface),
            Err(error) => {
                notes::failure(&format!(
                    "ProGPU.Rust could not create a window surface: {error}"
                ));
                None
            }
        }
    }

    fn configure(&self, swap_chain: &mut SwapChain, width: u32, height: u32) -> bool {
        swap_chain.config = None;
        let Some(config) = choose_configuration(&swap_chain.surface, self.gpu.device().adapter(), width, height) else {
            notes::failure("the window surface has no BGRA8/RGBA8 unorm format");
            return false;
        };
        let target_format = if config.format == wgpu::TextureFormat::Bgra8Unorm {
            TargetFormat::Bgra8
        } else {
            TargetFormat::Rgba8
        };
        if swap_chain
            .engine
            .as_ref()
            .is_none_or(|(fmt, _)| *fmt != config.format)
        {
            let engine = if target_format == TargetFormat::Bgra8 {
                self.gpu.bgra_layer().cloned()
            } else {
                self.gpu.engine(target_format)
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
            let Some(surface) = self.create_surface(handle) else {
                return;
            };
            *slot = Some(SwapChain {
                surface,
                window_handle: raw_handle,
                config: None,
                engine: None,
                reconfigure: false,
            });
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
            if suboptimal {
                swap_chain.reconfigure = true;
            }
            let Some((_, engine)) = swap_chain.engine.as_ref() else {
                return;
            };
            let view = frame
                .texture
                .create_view(&wgpu::TextureViewDescriptor::default());
            let drawn =
                recording.render(engine, &view, Some(&frame.texture), width, height, false);
            drop(view);
            if let Err(error) = drawn {
                notes::failure(&format!("a frame of a window was not drawn: {error}"));
            } else {
                self.gpu.device().queue().present(frame);
            }
            return;
        }
    }
}

pub(crate) struct WindowRenderTarget {
    state: Rc<WindowState>,
    platform_surface: Arc<dyn IPlatformRenderSurface>,
    scene: Rc<RefCell<Option<SceneBuilder>>>,
}

impl WindowRenderTarget {
    pub(crate) fn try_new(
        gpu: &Rc<Gpu>,
        display: &Rc<WindowDisplay>,
        surfaces: &[Arc<dyn IPlatformRenderSurface>],
    ) -> Option<Self> {
        let surface = surfaces
            .iter()
            .find(|surface| native_handle(&***surface).is_some())?;
        Some(Self {
            state: Rc::new(WindowState {
                gpu: gpu.clone(),
                display: display.clone(),
                swap_chain: RefCell::new(None),
                disposed: Cell::new(false),
            }),
            platform_surface: surface.clone(),
            scene: Rc::new(RefCell::new(None)),
        })
    }
}

impl IRenderTarget for WindowRenderTarget {
    fn properties(&self) -> RenderTargetProperties {
        RenderTargetProperties {
            retains_previous_frame_contents: true,
            is_suitable_for_direct_rendering: true,
        }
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

        let scene = self.scene.borrow_mut().take().unwrap_or_default();
        let (state, slot) = (self.state.clone(), self.scene.clone());
        let context = ProGpuDrawingContext::with_gpu(
            scene,
            Some(self.state.gpu.clone()),
            Some(Box::new(move |mut recording| {
                state.present(&*handle, size, &mut recording);
                crate::perf::window_frame();
                *slot.borrow_mut() = Some(recording.scene);
            })),
        )
        .with_target_size(size.width as u32, size.height as u32)
        .with_scene_info(scene_info);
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
