//! The render target of a window in the DXGI swap chain mode: a flip-model
//! swap chain of the window on the Direct3D 11 device of the context of
//! ANGLE, whose back buffer is wrapped as an EGL surface for each frame.

use super::dxgi_connection::DxgiConnection;
use super::{
    IDXGIDevice, IDXGIFactory2, IDXGISwapChain1, DXGI_ALPHA_MODE, DXGI_FORMAT, DXGI_MWA, DXGI_SWAP_CHAIN_DESC1,
    DXGI_SCALING, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT,
};
use crate::interop::unmanaged_methods::{get_client_rect, RECT};
use crate::open_gl::angle::{AngleContextDisplay, AngleWin32EglDisplay};
use ferroui_graphics_contracts::platform::surfaces::IPlatformRenderSurfaceRenderTarget;
use ferroui_graphics_contracts::platform::{IPlatformGraphicsContext, PlatformRenderTargetState, RenderTargetError, RenderTargetSceneInfo};
use ferroui_platform_core::IDisposable;
use ferroui_platform_core::IOptionalFeatureProvider;
use ferroui_microcom::{ComPtr, Guid, IUnknown, Interface};
use ferroui_opengl::egl::{
    EglContext, EglPlatformSurfaceRenderTarget, EglPlatformSurfaceRenderTargetBase, EglSurface, IEglWindowGlPlatformSurfaceInfo,
};
use ferroui_opengl::surfaces::{IGlPlatformSurfaceRenderTarget, IGlPlatformSurfaceRenderingSession};
use std::any::TypeId;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// `DXGI_PRESENT_ALLOW_TEARING`: low-latency flip-model present when `sync_interval == 0`.
const DXGI_PRESENT_ALLOW_TEARING: u32 = 0x0000_0200;

/// What a render target holds until it is disposed.
struct Chain {
    _dxgi_device: ComPtr<IDXGIDevice>,
    _dxgi_factory: ComPtr<IDXGIFactory2>,
    swap_chain: ComPtr<IDXGISwapChain1>,
}

pub(crate) struct DxgiRenderTarget {
    base: EglPlatformSurfaceRenderTargetBase,
    window: Arc<dyn IEglWindowGlPlatformSurfaceInfo>,
    /// Held as in the reference, which does not use it either.
    _connection: Arc<DxgiConnection>,
    /// The display of ANGLE of the context (`(AngleWin32EglDisplay)context.Display`).
    display: Rc<AngleWin32EglDisplay>,
    /// `None` once disposed.
    chain: RefCell<Option<Chain>>,
    flags_used: u32,
    allow_tearing: Arc<AtomicBool>,

    render_texture: RefCell<Option<ComPtr<IUnknown>>>,
    client_rect: Cell<RECT>,
    surface: RefCell<Option<Rc<EglSurface>>>,
}

impl DxgiRenderTarget {
    // DXGI_FORMAT_B8G8R8A8_UNORM is target texture format as per ANGLE documentation

    pub const DXGI_USAGE_RENDER_TARGET_OUTPUT: u32 = 0x0000_0020;
    const ID3D11_TEXTURE2D_GUID: Guid = super::ID3D11Texture2D::IID;

    /// The swap chain of the window on the device of the context. A
    /// failure is the exception of the reference, as its message.
    ///
    /// The reference casts the display of the context to the display of
    /// ANGLE; a context of the port has the wrapper as a feature
    /// (`D3D11AngleWin32PlatformGraphics`), with its own shared handle.
    pub fn new(
        window: Arc<dyn IEglWindowGlPlatformSurfaceInfo>,
        context: &EglContext,
        connection: Arc<DxgiConnection>,
    ) -> Result<DxgiRenderTarget, String> {
        let no_display = || "Unable to cast the display of the context to type 'AngleWin32EglDisplay'.".to_owned();
        let feature = context.try_get_feature(TypeId::of::<AngleContextDisplay>()).ok_or_else(no_display)?;
        let feature = feature.downcast_ref::<AngleContextDisplay>().ok_or_else(no_display)?;
        let display = feature.display.clone();
        let context = feature.context.upgrade().ok_or_else(|| "Cannot access a disposed object. Object name: 'EglContext'.".to_owned())?;

        // the D3D device is expected to at least be an ID3D11Device
        let device = display.get_direct3d_device().map_err(|error| error.to_string())?;
        // SAFETY: the display answers with a pointer to its device of
        // Direct3D, which lives as long as the display; a reference is
        // taken for the time of the query below.
        let pdevice = unsafe { ComPtr::<IUnknown>::from_raw_add_ref(device as *mut IUnknown) }
            .ok_or_else(|| "The display has no Direct3D device".to_owned())?;

        let failed = |call: &str| {
            let call = call.to_owned();
            move |error: ferroui_microcom::HResult| format!("{call} failed: {error}")
        };
        let dxgi_device = pdevice.cast::<IDXGIDevice>().map_err(failed("QueryInterface(IDXGIDevice)"))?;

        // only needing the adapter pointer to ask it for the IDXGI Factory
        let dxgi_factory = {
            let adapter_pointer = dxgi_device
                .get_adapter()
                .map_err(failed("IDXGIDevice::GetAdapter"))?
                .ok_or_else(|| "IDXGIDevice::GetAdapter returned no adapter".to_owned())?;
            let factory_guid = IDXGIFactory2::IID;
            // SAFETY: the identifier is a value of this frame; the result
            // is the parent as the interface asked for, with a reference
            // this function owns.
            let parent = unsafe { adapter_pointer.get_parent(&factory_guid) }.map_err(failed("IDXGIAdapter::GetParent"))?;
            // SAFETY: as above.
            unsafe { ComPtr::<IDXGIFactory2>::from_raw(parent.cast()) }
                .ok_or_else(|| "IDXGIAdapter::GetParent returned no factory".to_owned())?
        };

        let mut dxgi_swap_chain_desc = DXGI_SWAP_CHAIN_DESC1::default();

        // standard swap chain really.
        dxgi_swap_chain_desc.format = DXGI_FORMAT::DXGI_FORMAT_B8G8R8A8_UNORM;
        dxgi_swap_chain_desc.sample_desc.count = 1;
        dxgi_swap_chain_desc.sample_desc.quality = 0;
        dxgi_swap_chain_desc.buffer_usage = Self::DXGI_USAGE_RENDER_TARGET_OUTPUT;
        dxgi_swap_chain_desc.alpha_mode = DXGI_ALPHA_MODE::DXGI_ALPHA_MODE_IGNORE;
        dxgi_swap_chain_desc.width = window.size().width as u32;
        dxgi_swap_chain_desc.height = window.size().height as u32;
        dxgi_swap_chain_desc.buffer_count = 2;
        dxgi_swap_chain_desc.swap_effect = DXGI_SWAP_EFFECT::DXGI_SWAP_EFFECT_FLIP_DISCARD;
        // Not from upstream, which leaves the scaling at `DXGI_SCALING_STRETCH`: a frame that lags
        // the size of the window during a resize was stretched to it. With `DXGI_SCALING_NONE`
        // (a flip-model swap chain) it is shown at its own size from the top left corner until
        // the frame of the new size, which `WM_PAINT` renders synchronously, is presented (issue
        // 476, cooperative resize; the gravity of the X11 backend is the same).
        dxgi_swap_chain_desc.scaling = DXGI_SCALING::DXGI_SCALING_NONE;

        // Prefer DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING for low-latency windowed flip-model presents;
        // fall back cleanly to flags = 0 on adapters/VMs without tearing support.
        let mut flags_used = DXGI_SWAP_CHAIN_FLAG::DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING.0 as u32;
        dxgi_swap_chain_desc.flags = flags_used;

        let device_unknown: &IUnknown = &dxgi_device;
        // SAFETY: the description is a structure of this frame that lives
        // through the call; no full-screen description and no output.
        let swap_chain = match unsafe {
            dxgi_factory.create_swap_chain_for_hwnd(
                Some(device_unknown),
                window.handle(),
                &mut dxgi_swap_chain_desc,
                std::ptr::null_mut(),
                None,
            )
        } {
            Ok(Some(swap_chain)) => swap_chain,
            _ => {
                flags_used = 0;
                dxgi_swap_chain_desc.flags = 0;
                unsafe {
                    dxgi_factory.create_swap_chain_for_hwnd(
                        Some(device_unknown),
                        window.handle(),
                        &mut dxgi_swap_chain_desc,
                        std::ptr::null_mut(),
                        None,
                    )
                }
                .map_err(failed("IDXGIFactory2::CreateSwapChainForHwnd"))?
                .ok_or_else(|| "IDXGIFactory2::CreateSwapChainForHwnd returned no swap chain".to_owned())?
            }
        };

        dxgi_factory
            .make_window_association(
                window.handle(),
                (DXGI_MWA::DXGI_MWA_NO_ALT_ENTER.0 | DXGI_MWA::DXGI_MWA_NO_PRINT_SCREEN.0) as u32,
            )
            .map_err(failed("IDXGIFactory::MakeWindowAssociation"))?;

        let client_rect = get_client_rect(window.handle());

        Ok(DxgiRenderTarget {
            base: EglPlatformSurfaceRenderTargetBase::new(context),
            window,
            _connection: connection,
            display,
            chain: RefCell::new(Some(Chain { _dxgi_device: dxgi_device, _dxgi_factory: dxgi_factory, swap_chain })),
            flags_used,
            allow_tearing: Arc::new(AtomicBool::new(flags_used != 0)),
            render_texture: RefCell::new(None),
            client_rect: Cell::new(client_rect),
            surface: RefCell::new(None),
        })
    }

    fn release_surface(&self) {
        if let Some(surface) = self.surface.borrow_mut().take() {
            surface.dispose();
        }
    }

    /// The frame: the back buffer of the swap chain as an EGL surface,
    /// presented when the session is disposed.
    fn begin_frame(
        &self,
        swap_chain: &ComPtr<IDXGISwapChain1>,
        p_client_rect: RECT,
        size: ferroui_geometry::PixelSize,
        on_finish: Rc<dyn Fn()>,
    ) -> Result<Rc<dyn IGlPlatformSurfaceRenderingSession>, String> {
        if !Self::rects_equal(&p_client_rect, &self.client_rect.get()) {
            // we gotta resize
            if self.render_texture.borrow().is_some() {
                self.release_surface();
                *self.render_texture.borrow_mut() = None;
            }

            swap_chain
                .resize_buffers(
                    2,
                    size.width as u32,
                    size.height as u32,
                    DXGI_FORMAT::DXGI_FORMAT_B8G8R8A8_UNORM,
                    self.flags_used,
                )
                .map_err(|error| format!("IDXGISwapChain::ResizeBuffers failed: {error}"))?;
            self.client_rect.set(p_client_rect);
        }

        // Get swapchain texture here
        let existing = self.render_texture.borrow().clone();
        let texture = match existing {
            Some(texture) => texture,
            None => {
                self.release_surface();

                let texture_guid = Self::ID3D11_TEXTURE2D_GUID;
                // SAFETY: the identifier is a value of this frame; the
                // result is the buffer as the interface asked for, with a
                // reference this function owns.
                let buffer = unsafe { swap_chain.get_buffer(0, &texture_guid) }
                    .map_err(|error| format!("IDXGISwapChain::GetBuffer failed: {error}"))?;
                // SAFETY: as above.
                unsafe { ComPtr::<IUnknown>::from_raw(buffer.cast()) }
                    .ok_or_else(|| "IDXGISwapChain::GetBuffer returned no buffer".to_owned())?
            }
        };
        *self.render_texture.borrow_mut() = Some(texture.clone());

        let existing = self.surface.borrow().clone();
        let surface = match existing {
            Some(surface) => surface,
            None => {
                // I also have to get the pointer to this texture directly
                let surface = self
                    .display
                    .wrap_direct3d11_texture_with_offset(texture.as_ptr() as isize, 0, 0, size.width, size.height)
                    .map_err(|error| error.to_string())?;
                *self.surface.borrow_mut() = Some(surface.clone());
                surface
            }
        };

        self.base
            .begin_draw(&surface, size, self.window.scaling(), Some(on_finish), true, None, true)
            .map_err(|error| error.to_string())
    }

    pub(crate) fn rects_equal(l: &RECT, r: &RECT) -> bool {
        (l.left == r.left) && (l.top == r.top) && (l.right == r.right) && (l.bottom == r.bottom)
    }
}

impl EglPlatformSurfaceRenderTarget for DxgiRenderTarget {
    fn base(&self) -> &EglPlatformSurfaceRenderTargetBase {
        &self.base
    }

    /// # Panics
    /// Panics when the target was disposed ("No chain to draw on") and
    /// when the frame cannot be begun (the exceptions of the reference).
    fn begin_draw_core(&self, scene_info: &RenderTargetSceneInfo) -> Rc<dyn IGlPlatformSurfaceRenderingSession> {
        self.try_begin_draw_core(scene_info).unwrap_or_else(|error| panic!("{error}"))
    }

    fn try_begin_draw_core(
        &self,
        scene_info: &RenderTargetSceneInfo,
    ) -> Result<Rc<dyn IGlPlatformSurfaceRenderingSession>, RenderTargetError> {
        let Some(swap_chain) = self.chain.borrow().as_ref().map(|chain| chain.swap_chain.clone()) else {
            return Err(ferroui_geometry::RenderTargetCorruptedError::new_with_message("No chain to draw on").into());
        };
        let p_client_rect = get_client_rect(self.window.handle());
        let size = ferroui_geometry::PixelSize::new(
            p_client_rect.right - p_client_rect.left,
            p_client_rect.bottom - p_client_rect.top,
        );
        if size.width <= 0 || size.height <= 0 {
            return Err(ferroui_geometry::RenderTargetNotReadyError::new().into());
        }
        if scene_info.size.width > 0
            && scene_info.size.height > 0
            && ((scene_info.size.width - size.width).abs() > 1 || (scene_info.size.height - size.height).abs() > 1)
        {
            return Err(ferroui_geometry::RenderTargetNotReadyError::new().into());
        }

        let context_lock = self.base.context().ensure_current();
        let on_finish: Rc<dyn Fn()> = {
            let swap_chain = swap_chain.clone();
            let context_lock = context_lock.clone();
            let allow_tearing = self.allow_tearing.clone();
            Rc::new(move || {
                if allow_tearing.load(Ordering::Relaxed) {
                    if swap_chain.present(0, DXGI_PRESENT_ALLOW_TEARING) < 0 {
                        allow_tearing.store(false, Ordering::Relaxed);
                        swap_chain.present(0, 0);
                    }
                } else {
                    swap_chain.present(0, 0);
                }
                context_lock.dispose();
            })
        };
        match self.begin_frame(&swap_chain, p_client_rect, size, on_finish) {
            Ok(session) => Ok(session),
            Err(error) => {
                self.release_surface();
                *self.render_texture.borrow_mut() = None;
                context_lock.dispose();
                Err(ferroui_geometry::RenderTargetCorruptedError::new_with_message(error).into())
            }
        }
    }

    fn dispose(&self) {
        self.release_surface();
        *self.render_texture.borrow_mut() = None;
        *self.chain.borrow_mut() = None;
    }
}

impl Drop for DxgiRenderTarget {
    fn drop(&mut self) {
        EglPlatformSurfaceRenderTarget::dispose(self);
    }
}

impl IPlatformRenderSurfaceRenderTarget for DxgiRenderTarget {
    fn state(&self) -> PlatformRenderTargetState {
        EglPlatformSurfaceRenderTarget::state(self)
    }
}

impl IGlPlatformSurfaceRenderTarget for DxgiRenderTarget {
    fn begin_draw(&self, scene_info: &RenderTargetSceneInfo) -> Rc<dyn IGlPlatformSurfaceRenderingSession> {
        EglPlatformSurfaceRenderTarget::begin_draw(self, scene_info)
    }

    fn try_begin_draw(
        &self,
        scene_info: &RenderTargetSceneInfo,
    ) -> Result<Rc<dyn IGlPlatformSurfaceRenderingSession>, RenderTargetError> {
        EglPlatformSurfaceRenderTarget::try_begin_draw(self, scene_info)
    }

    fn dispose(&self) {
        EglPlatformSurfaceRenderTarget::dispose(self)
    }
}

#[cfg(test)]
mod tests {
    // Not from upstream: the reference has no tests of the render target.
    use super::*;

    #[test]
    fn rectangles_are_compared_by_their_four_edges() {
        let rect = RECT { left: 0, top: 0, right: 640, bottom: 400 };
        assert!(DxgiRenderTarget::rects_equal(&rect, &rect.clone()));
        assert!(!DxgiRenderTarget::rects_equal(&rect, &RECT { right: 641, ..rect }));
        assert!(!DxgiRenderTarget::rects_equal(&rect, &RECT { bottom: 399, ..rect }));
        assert!(!DxgiRenderTarget::rects_equal(&rect, &RECT { left: 1, ..rect }));
        assert!(!DxgiRenderTarget::rects_equal(&rect, &RECT { top: -1, ..rect }));
        assert_eq!(0x20, DxgiRenderTarget::DXGI_USAGE_RENDER_TARGET_OUTPUT);
    }
}
