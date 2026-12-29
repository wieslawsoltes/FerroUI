//! An OpenGL surface over a DXGI swap chain a host owns: by default a
//! composition swap chain, or one the host creates itself through a factory
//! function it gives the surface (such as `IDXGIFactory2::CreateSwapChainForCoreWindow`
//! for the UWP host, `ferroui-uwp`). The host reports pixel size and render
//! scaling and receives the swap chain handle when the first render target
//! creates it.

use crate::direct_x::{
    DxgiErrorExtensions, DXGI_ALPHA_MODE, DXGI_ERROR, DXGI_FORMAT, DXGI_SAMPLE_DESC,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT,
};
use ferroui_geometry::PixelSize;

/// `DXGI_USAGE_RENDER_TARGET_OUTPUT`.
pub(crate) const DXGI_USAGE_RENDER_TARGET_OUTPUT: u32 = 0x0000_0020;

/// Default swap-chain buffer count (double buffered flip-model).
pub(crate) const SWAP_CHAIN_BUFFER_COUNT: u32 = 2;

/// Maximum DXGI `Present` sync interval (`0..=4`).
pub(crate) const MAX_PRESENT_SYNC_INTERVAL: u32 = 4;

/// Clamps swap-chain dimensions to at least one pixel per axis (DXGI refuses zero).
pub(crate) fn clamped_swap_chain_size(size: PixelSize) -> PixelSize {
    PixelSize::new(size.width.max(1), size.height.max(1))
}

/// Builds the default flip-model DXGI swap-chain description handed to a
/// host-supplied [`CreateSwapChainFunc`] or used for a composition swap chain.
pub(crate) fn default_swap_chain_desc(size: PixelSize) -> DXGI_SWAP_CHAIN_DESC1 {
    let clamped = clamped_swap_chain_size(size);
    DXGI_SWAP_CHAIN_DESC1 {
        format: DXGI_FORMAT::DXGI_FORMAT_B8G8R8A8_UNORM,
        sample_desc: DXGI_SAMPLE_DESC { count: 1, quality: 0 },
        buffer_usage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        buffer_count: SWAP_CHAIN_BUFFER_COUNT,
        swap_effect: DXGI_SWAP_EFFECT::DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
        alpha_mode: DXGI_ALPHA_MODE::DXGI_ALPHA_MODE_PREMULTIPLIED,
        width: clamped.width as u32,
        height: clamped.height as u32,
        flags: 0,
        ..Default::default()
    }
}

/// Whether the host's reported pixel size is valid and within 1 px of the
/// scene's requested pixel size (when the scene specifies positive dimensions).
pub(crate) fn dimensions_in_sync(scene_size: PixelSize, host_size: PixelSize) -> bool {
    if host_size.width <= 0 || host_size.height <= 0 {
        return false;
    }
    if scene_size.width > 0
        && scene_size.height > 0
        && ((scene_size.width - host_size.width).abs() > 1
            || (scene_size.height - host_size.height).abs() > 1)
    {
        return false;
    }
    true
}

/// Clamps a requested DXGI `Present` sync interval into the valid `0..=4` range.
pub(crate) fn clamp_sync_interval(sync_interval: u32) -> u32 {
    sync_interval.min(MAX_PRESENT_SYNC_INTERVAL)
}

/// Whether a raw `HRESULT` returned by `IDXGISwapChain::Present` indicates
/// that the underlying D3D11 device has been lost or reset.
pub(crate) fn is_present_device_lost(hr: i32) -> bool {
    DXGI_ERROR(hr as u32).is_device_lost_error()
}

// Public ANGLE surface for hosts outside `ferroui-win32` (such as `ferroui-uwp`
// supplying a `CoreWindow` swap chain via `CreateSwapChainForCoreWindow`).
#[cfg(windows)]
pub use imp::{CreateSwapChainFunc, SwapChainGlRenderTarget, SwapChainGlSurface};

#[cfg(windows)]
mod imp {
    use super::super::{AngleContextDisplay, AngleWin32EglDisplay};
    use super::{
        clamp_sync_interval, default_swap_chain_desc, dimensions_in_sync, is_present_device_lost,
        SWAP_CHAIN_BUFFER_COUNT,
    };
    use crate::direct_x::{
        inverse_scale_transform, IDXGIDevice, IDXGIFactory2, IDXGISwapChain1, DXGI_FORMAT,
        DXGI_MATRIX_3X2_F, DXGI_SWAP_CHAIN_DESC1, IDXGI_SWAP_CHAIN3_GUID,
        SET_MATRIX_TRANSFORM_SLOT,
    };
    use crate::sync_root::SharedCom;
    use ferroui_geometry::PixelSize;
    use ferroui_graphics_contracts::platform::surfaces::{
        IPlatformRenderSurface, IPlatformRenderSurfaceRenderTarget,
    };
    use ferroui_graphics_contracts::platform::{
        IPlatformGraphicsContext, PlatformRenderTargetState, RenderTargetError,
        RenderTargetSceneInfo,
    };
    use ferroui_platform_core::{IDisposable, IOptionalFeatureProvider};
    use ferroui_microcom::{ComPtr, Guid, HResult, IUnknown, Interface, RawHResult};
    use ferroui_opengl::egl::{
        EglContext, EglGlPlatformSurfaceBase, EglPlatformSurfaceRenderTarget,
        EglPlatformSurfaceRenderTargetBase, EglSurface,
    };
    use ferroui_opengl::surfaces::{
        IGlPlatformSurface, IGlPlatformSurfaceRenderTarget, IGlPlatformSurfaceRenderingSession,
    };
    use ferroui_opengl::IGlContext;
    use std::any::{Any, TypeId};
    use std::cell::{Cell, RefCell};
    use std::ffi::c_void;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Arc, Mutex, PoisonError};

    #[link(name = "dxgi", kind = "raw-dylib")]
    extern "system" {
        fn CreateDXGIFactory2(
            flags: u32,
            riid: *const Guid,
            pp_factory: *mut *mut c_void,
        ) -> RawHResult;
    }

    /// Creates the swap chain of a host that supplies its own DXGI swap chain
    /// (for example `IDXGIFactory2::CreateSwapChainForCoreWindow` in `ferroui-uwp`).
    ///
    /// It receives the DXGI factory associated with ANGLE's adapter, ANGLE's
    /// `IDXGIDevice` as `&IUnknown`, and a mutable default flip-model
    /// [`DXGI_SWAP_CHAIN_DESC1`] (two BGRA8 buffers, flip sequential,
    /// premultiplied alpha, sized to the host) that the callback may adjust.
    /// Called on the rendering thread when the first render target is created
    /// and again whenever ANGLE's D3D11 device is recreated after device loss;
    /// the previous swap chain is released first. Swap chains created by a
    /// custom factory do not receive a composition inverse-scale transform.
    pub type CreateSwapChainFunc = Arc<
        dyn Fn(
                &IDXGIFactory2,
                &IUnknown,
                &mut DXGI_SWAP_CHAIN_DESC1,
            ) -> Result<ComPtr<IDXGISwapChain1>, String>
            + Send
            + Sync,
    >;

    /// The swap chain as its first and (for composition swap chains) third
    /// version, tagged with the raw `ID3D11Device` address it was created on.
    struct SwapChain {
        swap_chain: SharedCom<IDXGISwapChain1>,
        swap_chain3: Option<SharedCom<IUnknown>>,
        /// The `ID3D11Device` of the ANGLE display as a pointer address, used
        /// to detect device recreation after device loss. The swap chain keeps
        /// its device alive so the address cannot be reused while it lives.
        device: isize,
    }

    struct Inner {
        get_size_func: Arc<dyn Fn() -> PixelSize + Send + Sync>,
        get_scaling_func: Arc<dyn Fn() -> f64 + Send + Sync>,
        set_swap_chain_callback: Arc<dyn Fn(isize) + Send + Sync>,
        create_swap_chain_func: Option<CreateSwapChainFunc>,
        present_sync_interval: AtomicU32,
        swap_chain: Mutex<Option<SwapChain>>,
    }

    /// An ANGLE OpenGL render surface backed by a host-owned or host-created
    /// DXGI swap chain.
    ///
    /// Thread-safe handle shared with the compositor; host callbacks run on
    /// the thread that renders.
    pub struct SwapChainGlSurface {
        inner: Arc<Inner>,
    }

    impl SwapChainGlSurface {
        /// Creates a surface backed by a DXGI composition swap chain
        /// (`CreateSwapChainForComposition`).
        ///
        /// `set_swap_chain_callback` receives the raw `IDXGISwapChain1` pointer
        /// (borrowed; callers that retain it must `AddRef`) when the swap chain
        /// is created.
        pub fn new(
            get_size_func: Arc<dyn Fn() -> PixelSize + Send + Sync>,
            get_scaling_func: Arc<dyn Fn() -> f64 + Send + Sync>,
            set_swap_chain_callback: Arc<dyn Fn(isize) + Send + Sync>,
        ) -> Arc<SwapChainGlSurface> {
            Self::create(get_size_func, get_scaling_func, set_swap_chain_callback, None)
        }

        /// Creates a surface whose DXGI swap chain is created by
        /// `create_swap_chain_func` (for example `CreateSwapChainForCoreWindow`
        /// on UWP/Xbox).
        pub fn with_swap_chain_factory(
            get_size_func: Arc<dyn Fn() -> PixelSize + Send + Sync>,
            get_scaling_func: Arc<dyn Fn() -> f64 + Send + Sync>,
            set_swap_chain_callback: Arc<dyn Fn(isize) + Send + Sync>,
            create_swap_chain_func: CreateSwapChainFunc,
        ) -> Arc<SwapChainGlSurface> {
            Self::create(
                get_size_func,
                get_scaling_func,
                set_swap_chain_callback,
                Some(create_swap_chain_func),
            )
        }

        fn create(
            get_size_func: Arc<dyn Fn() -> PixelSize + Send + Sync>,
            get_scaling_func: Arc<dyn Fn() -> f64 + Send + Sync>,
            set_swap_chain_callback: Arc<dyn Fn(isize) + Send + Sync>,
            create_swap_chain_func: Option<CreateSwapChainFunc>,
        ) -> Arc<SwapChainGlSurface> {
            Arc::new(SwapChainGlSurface {
                inner: Arc::new(Inner {
                    get_size_func,
                    get_scaling_func,
                    set_swap_chain_callback,
                    create_swap_chain_func,
                    present_sync_interval: AtomicU32::new(1),
                    swap_chain: Mutex::new(None),
                }),
            })
        }

        /// Sets the DXGI `Present` sync interval (`0..=4`, default `1` for vsync).
        pub fn set_present_sync_interval(&self, sync_interval: u32) {
            self.inner
                .present_sync_interval
                .store(clamp_sync_interval(sync_interval), Ordering::Relaxed);
        }

        /// Applies the inverse-scale matrix transform to a composition swap chain.
        pub(crate) fn set_inverse_scale_transform(&self, scaling: f64) -> Result<(), HResult> {
            let swap_chain = self.inner.swap_chain.lock().unwrap_or_else(PoisonError::into_inner);
            let (Some(swap_chain3), Some(mut inverse_scale)) = (
                swap_chain.as_ref().and_then(|swap_chain| swap_chain.swap_chain3.as_ref()),
                inverse_scale_transform(scaling),
            ) else {
                return Ok(());
            };

            let this = swap_chain3.as_ptr().cast::<c_void>();
            // SAFETY: `swap_chain3` was obtained via `QueryInterface(IDXGISwapChain3)`,
            // which inherits `IDXGISwapChain2::SetMatrixTransform` at `SET_MATRIX_TRANSFORM_SLOT`.
            HResult::check(unsafe {
                let vtable = *this.cast::<*const *const c_void>();
                let set_matrix_transform: unsafe extern "system" fn(
                    *mut c_void,
                    *mut DXGI_MATRIX_3X2_F,
                ) -> RawHResult = std::mem::transmute(*vtable.add(SET_MATRIX_TRANSFORM_SLOT));
                set_matrix_transform(this, &mut inverse_scale)
            })
        }

        fn obtain_dxgi_factory(dxgi_device: &ComPtr<IDXGIDevice>) -> Result<ComPtr<IDXGIFactory2>, String> {
            let failed = |call: &'static str| move |error: HResult| format!("{call} failed: {error}");
            let factory_guid = IDXGIFactory2::IID;
            // Prefer the parent factory of the device's own adapter (required by DXGI/UWP
            // for `CreateSwapChainForCoreWindow` and avoids multi-adapter mismatches).
            if let Ok(Some(adapter)) = dxgi_device.get_adapter() {
                // SAFETY: `factory_guid` lives through the call; on success `parent` is a
                // newly owned `IDXGIFactory2` pointer.
                if let Ok(parent) = unsafe { adapter.get_parent(&factory_guid) } {
                    if let Some(factory) = unsafe { ComPtr::<IDXGIFactory2>::from_raw(parent.cast()) } {
                        return Ok(factory);
                    }
                }
            }
            let mut factory_ptr = std::ptr::null_mut();
            // SAFETY: `factory_guid` and `factory_ptr` are valid stack locations for the call.
            HResult::check(unsafe { CreateDXGIFactory2(0, &factory_guid, &mut factory_ptr) })
                .map_err(failed("CreateDXGIFactory2"))?;
            // SAFETY: `CreateDXGIFactory2` succeeded and transferred ownership of the pointer.
            unsafe { ComPtr::<IDXGIFactory2>::from_raw(factory_ptr.cast()) }
                .ok_or_else(|| "CreateDXGIFactory2 returned no factory".to_owned())
        }

        fn create_swap_chain(&self, d3d_device_ptr: isize) -> Result<ComPtr<IDXGISwapChain1>, String> {
            let failed = |call: &'static str| move |error: HResult| format!("{call} failed: {error}");
            // SAFETY: ANGLE's display owns the `ID3D11Device` for the lifetime of the display;
            // `from_raw_add_ref` takes an owned reference for this scope.
            let d3d_device = unsafe { ComPtr::<IUnknown>::from_raw_add_ref(d3d_device_ptr as *mut IUnknown) }
                .ok_or_else(|| "The display has no Direct3D device".to_owned())?;

            let dxgi_device = d3d_device.cast::<IDXGIDevice>().map_err(failed("QueryInterface(IDXGIDevice)"))?;
            drop(d3d_device);

            let dxgi_factory = Self::obtain_dxgi_factory(&dxgi_device)?;
            let pixel_size = (self.inner.get_size_func)();
            let mut desc = default_swap_chain_desc(pixel_size);

            let device_unknown: &IUnknown = &dxgi_device;
            if let Some(create_swap_chain_func) = &self.inner.create_swap_chain_func {
                return create_swap_chain_func(&dxgi_factory, device_unknown, &mut desc);
            }
            // SAFETY: `desc` lives through the call; `device_unknown` is a live COM object.
            unsafe { dxgi_factory.create_swap_chain_for_composition(Some(device_unknown), &mut desc, None) }
                .map_err(failed("IDXGIFactory2::CreateSwapChainForComposition"))?
                .ok_or_else(|| "IDXGIFactory2::CreateSwapChainForComposition returned no swap chain".to_owned())
        }

        fn ensure_swap_chain(&self, display: &AngleWin32EglDisplay) -> Result<ComPtr<IDXGISwapChain1>, String> {
            let d3d_device_ptr = display.get_direct3d_device().map_err(|error| error.to_string())?;
            {
                let mut existing = self.inner.swap_chain.lock().unwrap_or_else(PoisonError::into_inner);
                match existing.as_ref() {
                    Some(existing) if existing.device == d3d_device_ptr => {
                        return Ok((*existing.swap_chain).clone());
                    }
                    // Release the stale swap chain before creating a replacement on the new device
                    // (a CoreWindow may only have one swap chain attached at a time).
                    Some(_) => drop(existing.take()),
                    None => {}
                }
            }

            let swap_chain = self.create_swap_chain(d3d_device_ptr)?;
            let swap_chain_ptr = swap_chain.as_ptr() as isize;
            let swap_chain3 = if self.inner.create_swap_chain_func.is_some() {
                None
            } else {
                let swap_chain_unknown: &IUnknown = &swap_chain;
                let mut swap_chain3 = std::ptr::null_mut::<c_void>();
                // SAFETY: `swap_chain_unknown` is live and `swap_chain3` is a valid out pointer.
                let qi_hr = unsafe { swap_chain_unknown.query_interface_raw(&IDXGI_SWAP_CHAIN3_GUID, &mut swap_chain3) };
                // SAFETY: a successful `QueryInterface` transfers an owned reference.
                let swap_chain3 = (qi_hr == 0)
                    .then(|| unsafe { ComPtr::<IUnknown>::from_raw(swap_chain3.cast()) })
                    .flatten();
                let Some(swap_chain3) = swap_chain3 else {
                    return Err(format!("QI for IDXGISwapChain3 failed: HR=0x{qi_hr:08X}"));
                };
                // SAFETY: DXGI swap chains are free-threaded COM objects.
                Some(unsafe { SharedCom::new(swap_chain3) })
            };

            // SAFETY: DXGI swap chains are free-threaded COM objects.
            *self.inner.swap_chain.lock().unwrap_or_else(PoisonError::into_inner) = Some(SwapChain {
                swap_chain: unsafe { SharedCom::new(swap_chain.clone()) },
                swap_chain3,
                device: d3d_device_ptr,
            });

            self.set_inverse_scale_transform((self.inner.get_scaling_func)())
                .map_err(|error| format!("IDXGISwapChain2::SetMatrixTransform failed: {error}"))?;

            (self.inner.set_swap_chain_callback)(swap_chain_ptr);
            Ok(swap_chain)
        }

        /// Releases the cached swap chain (for example during view teardown).
        pub fn dispose_swap_chain(&self) {
            let swap_chain = self.inner.swap_chain.lock().unwrap_or_else(PoisonError::into_inner).take();
            drop(swap_chain);
        }
    }

    impl IPlatformRenderSurface for SwapChainGlSurface {
        fn try_get_surface_kind(&self, kind: TypeId) -> Option<Rc<dyn Any>> {
            if kind == TypeId::of::<dyn IGlPlatformSurface>() {
                let this: Rc<dyn IGlPlatformSurface> = Rc::new(SwapChainGlSurface { inner: self.inner.clone() });
                return Some(Rc::new(this));
            }
            None
        }

        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    impl EglGlPlatformSurfaceBase for SwapChainGlSurface {}

    impl IGlPlatformSurface for SwapChainGlSurface {
        /// # Panics
        /// Panics if `context` is not an ANGLE `EglContext` or if swap-chain
        /// creation fails.
        fn create_gl_render_target(&self, context: &Rc<dyn IGlContext>) -> Rc<dyn IGlPlatformSurfaceRenderTarget> {
            let Some(egl_context) = context.as_any().downcast_ref::<EglContext>() else {
                panic!("Unable to cast the context to type 'EglContext'.");
            };
            let feature = egl_context.try_get_feature(TypeId::of::<AngleContextDisplay>());
            let Some(feature) = feature.as_ref().and_then(|feature| feature.downcast_ref::<AngleContextDisplay>()) else {
                panic!("Unable to cast the display of the context to type 'AngleWin32EglDisplay'.");
            };
            let Some(egl_context) = feature.context.upgrade() else {
                panic!("Cannot access a disposed object. Object name: 'EglContext'.");
            };

            let swap_chain = match self.ensure_swap_chain(&feature.display) {
                Ok(swap_chain) => swap_chain,
                Err(error) => panic!("{error}"),
            };

            Rc::new(SwapChainGlRenderTarget {
                base: EglPlatformSurfaceRenderTargetBase::new(egl_context),
                display: feature.display.clone(),
                swap_chain: RefCell::new(Some(swap_chain)),
                owner: SwapChainGlSurface { inner: self.inner.clone() },
                render_texture: RefCell::new(None),
                surface: RefCell::new(None),
                last_size: Cell::new(PixelSize::default()),
                last_scaling: Cell::new(0.0),
            })
        }
    }

    /// ANGLE EGL render target bound to a [`SwapChainGlSurface`].
    pub struct SwapChainGlRenderTarget {
        base: EglPlatformSurfaceRenderTargetBase,
        display: Rc<AngleWin32EglDisplay>,
        swap_chain: RefCell<Option<ComPtr<IDXGISwapChain1>>>,
        owner: SwapChainGlSurface,

        render_texture: RefCell<Option<ComPtr<IUnknown>>>,
        surface: RefCell<Option<Rc<EglSurface>>>,
        last_size: Cell<PixelSize>,
        last_scaling: Cell<f64>,
    }

    impl SwapChainGlRenderTarget {
        const ID3D11_TEXTURE2D_GUID: Guid = crate::direct_x::ID3D11Texture2D::IID;

        fn release_surface(&self) {
            if let Some(surface) = self.surface.borrow_mut().take() {
                surface.dispose();
            }
        }

        fn begin_frame(
            &self,
            size: PixelSize,
            on_finish: Rc<dyn Fn()>,
        ) -> Result<Rc<dyn IGlPlatformSurfaceRenderingSession>, String> {
            let swap_chain = self
                .swap_chain
                .borrow()
                .clone()
                .ok_or_else(|| "The render target is disposed".to_owned())?;
            let scaling = (self.owner.inner.get_scaling_func)();

            if scaling != self.last_scaling.get() {
                self.owner
                    .set_inverse_scale_transform(scaling)
                    .map_err(|error| format!("IDXGISwapChain2::SetMatrixTransform failed: {error}"))?;
                self.last_scaling.set(scaling);
            }

            if size != self.last_size.get() {
                self.release_surface();
                *self.render_texture.borrow_mut() = None;

                swap_chain
                    .resize_buffers(
                        SWAP_CHAIN_BUFFER_COUNT,
                        size.width as u32,
                        size.height as u32,
                        DXGI_FORMAT::DXGI_FORMAT_B8G8R8A8_UNORM,
                        0,
                    )
                    .map_err(|error| format!("IDXGISwapChain::ResizeBuffers failed: {error}"))?;

                self.last_size.set(size);
            }

            let existing = self.render_texture.borrow().clone();
            let render_texture = match existing {
                Some(texture) => texture,
                None => {
                    self.release_surface();

                    let texture_guid = Self::ID3D11_TEXTURE2D_GUID;
                    // SAFETY: `texture_guid` lives through the call; `get_buffer` returns an
                    // owned `ID3D11Texture2D` pointer.
                    let buffer = unsafe { swap_chain.get_buffer(0, &texture_guid) }
                        .map_err(|error| format!("IDXGISwapChain::GetBuffer failed: {error}"))?;
                    // SAFETY: ownership transferred by `get_buffer`.
                    let texture = unsafe { ComPtr::<IUnknown>::from_raw(buffer.cast()) }
                        .ok_or_else(|| "IDXGISwapChain::GetBuffer returned no buffer".to_owned())?;
                    *self.render_texture.borrow_mut() = Some(texture.clone());
                    texture
                }
            };

            let existing = self.surface.borrow().clone();
            let surface = match existing {
                Some(surface) => surface,
                None => {
                    let surface = self
                        .display
                        .wrap_direct3d11_texture_with_offset(
                            render_texture.as_ptr() as isize,
                            0,
                            0,
                            size.width,
                            size.height,
                        )
                        .map_err(|error| error.to_string())?;
                    *self.surface.borrow_mut() = Some(surface.clone());
                    surface
                }
            };

            self.base
                .begin_draw(&surface, size, scaling, Some(on_finish), true, None, false)
                .map_err(|error| error.to_string())
        }
    }

    impl EglPlatformSurfaceRenderTarget for SwapChainGlRenderTarget {
        fn base(&self) -> &EglPlatformSurfaceRenderTargetBase {
            &self.base
        }

        fn begin_draw_core(&self, scene_info: &RenderTargetSceneInfo) -> Rc<dyn IGlPlatformSurfaceRenderingSession> {
            self.try_begin_draw_core(scene_info).unwrap_or_else(|error| panic!("{error}"))
        }

        fn try_begin_draw_core(
            &self,
            scene_info: &RenderTargetSceneInfo,
        ) -> Result<Rc<dyn IGlPlatformSurfaceRenderingSession>, RenderTargetError> {
            let size = (self.owner.inner.get_size_func)();
            if !dimensions_in_sync(scene_info.size, size) {
                return Err(ferroui_geometry::RenderTargetNotReadyError::new().into());
            }
            let context = self.base.context().clone();
            let context_lock = context.ensure_current();
            let sync_interval = self.owner.inner.present_sync_interval.load(Ordering::Relaxed);
            let on_finish: Rc<dyn Fn()> = {
                let swap_chain = self.swap_chain.borrow().clone();
                let context_lock = context_lock.clone();
                Rc::new(move || {
                    if let Some(swap_chain) = &swap_chain {
                        let hr = swap_chain.present(sync_interval, 0);
                        if is_present_device_lost(hr) {
                            context.notify_context_lost();
                        }
                    }
                    context_lock.dispose();
                })
            };
            match self.begin_frame(size, on_finish) {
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
            *self.swap_chain.borrow_mut() = None;
        }
    }

    impl Drop for SwapChainGlRenderTarget {
        fn drop(&mut self) {
            EglPlatformSurfaceRenderTarget::dispose(self);
        }
    }

    impl IPlatformRenderSurfaceRenderTarget for SwapChainGlRenderTarget {
        fn state(&self) -> PlatformRenderTargetState {
            EglPlatformSurfaceRenderTarget::state(self)
        }
    }

    impl IGlPlatformSurfaceRenderTarget for SwapChainGlRenderTarget {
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_swap_chain_description_clamps_non_positive_dimensions() {
        let desc = default_swap_chain_desc(PixelSize::new(0, -10));
        assert_eq!((desc.width, desc.height), (1, 1));
        assert!(desc.format == DXGI_FORMAT::DXGI_FORMAT_B8G8R8A8_UNORM);
        assert_eq!(desc.buffer_count, 2);
        assert_eq!(desc.buffer_usage, DXGI_USAGE_RENDER_TARGET_OUTPUT);
        assert_eq!(desc.swap_effect, DXGI_SWAP_EFFECT::DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL);
        assert_eq!(desc.alpha_mode, DXGI_ALPHA_MODE::DXGI_ALPHA_MODE_PREMULTIPLIED);

        let normal = default_swap_chain_desc(PixelSize::new(1920, 1080));
        assert_eq!((normal.width, normal.height), (1920, 1080));
    }

    #[test]
    fn dimensions_in_sync_enforces_positive_host_and_one_pixel_tolerance() {
        assert!(!dimensions_in_sync(PixelSize::new(800, 600), PixelSize::new(0, 600)));
        assert!(!dimensions_in_sync(PixelSize::new(800, 600), PixelSize::new(800, -1)));
        assert!(dimensions_in_sync(PixelSize::new(0, 0), PixelSize::new(800, 600)));
        assert!(dimensions_in_sync(PixelSize::new(800, 600), PixelSize::new(800, 600)));
        assert!(dimensions_in_sync(PixelSize::new(800, 600), PixelSize::new(801, 599)));
        assert!(!dimensions_in_sync(PixelSize::new(800, 600), PixelSize::new(802, 600)));
        assert!(!dimensions_in_sync(PixelSize::new(800, 600), PixelSize::new(800, 598)));
    }

    #[test]
    fn sync_interval_clamps_to_dxgi_range_and_detects_device_loss() {
        assert_eq!(clamp_sync_interval(0), 0);
        assert_eq!(clamp_sync_interval(1), 1);
        assert_eq!(clamp_sync_interval(4), 4);
        assert_eq!(clamp_sync_interval(99), 4);

        assert!(is_present_device_lost(DXGI_ERROR::DXGI_ERROR_DEVICE_REMOVED.0 as i32));
        assert!(is_present_device_lost(DXGI_ERROR::DXGI_ERROR_DEVICE_RESET.0 as i32));
        assert!(is_present_device_lost(DXGI_ERROR::DXGI_ERROR_DEVICE_HUNG.0 as i32));
        assert!(!is_present_device_lost(0));
    }

    #[cfg(windows)]
    #[test]
    fn with_swap_chain_factory_renders_frames_through_angle() {
        use crate::open_gl::angle::{
            is_angle_built_in, AnglePlatformGraphics, AngleWin32PlatformGraphicsFactory,
            SwapChainGlSurface,
        };
        use ferroui_graphics_contracts::platform::surfaces::IPlatformRenderSurface;
        use ferroui_graphics_contracts::platform::{
            CompositionTransparencyLevel, IPlatformGraphicsContext, RenderTargetSceneInfo,
        };
        use ferroui_opengl::surfaces::IGlPlatformSurface;
        use ferroui_opengl::IPlatformGraphicsOpenGlContextFactory;
        use std::any::TypeId;
        use std::rc::Rc;
        use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};
        use std::sync::Arc;

        if !is_angle_built_in() {
            return;
        }
        let Some(AnglePlatformGraphics::D3D11(graphics)) =
            AngleWin32PlatformGraphicsFactory::try_create(None, None)
        else {
            return;
        };

        let context = graphics.try_create_context(None).expect("ANGLE D3D11 GL context");
        let width = Arc::new(AtomicI32::new(128));
        let height = Arc::new(AtomicI32::new(64));
        let factory_calls = Arc::new(AtomicUsize::new(0));
        let swap_chain_callbacks = Arc::new(AtomicUsize::new(0));
        let dxgi_unavailable = Arc::new(AtomicBool::new(false));

        struct TempHwnd(isize);
        impl Drop for TempHwnd {
            fn drop(&mut self) {
                if self.0 != 0 {
                    unsafe {
                        windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(
                            self.0 as *mut std::ffi::c_void,
                        );
                    }
                }
            }
        }
        let temp_hwnd = Arc::new(std::sync::Mutex::new(TempHwnd(0)));

        let surface = SwapChainGlSurface::with_swap_chain_factory(
            {
                let (w, h) = (width.clone(), height.clone());
                Arc::new(move || PixelSize::new(w.load(Ordering::Relaxed), h.load(Ordering::Relaxed)))
            },
            Arc::new(|| 1.0),
            {
                let callbacks = swap_chain_callbacks.clone();
                Arc::new(move |ptr| {
                    assert_ne!(ptr, 0);
                    callbacks.fetch_add(1, Ordering::Relaxed);
                })
            },
            {
                let calls = factory_calls.clone();
                let temp_hwnd = temp_hwnd.clone();
                let unavailable = dxgi_unavailable.clone();
                Arc::new(move |factory, device, desc| {
                    calls.fetch_add(1, Ordering::Relaxed);
                    // Prefer composition swap chain on interactive desktops; fall back to a
                    // hidden HWND swap chain in headless Session 0 / SSH / CI environments where
                    // DWM composition returns DXGI_ERROR_NOT_CURRENTLY_AVAILABLE (0x887A0022).
                    if let Ok(Some(swap_chain)) =
                        unsafe { factory.create_swap_chain_for_composition(Some(device), desc, None) }
                    {
                        return Ok(swap_chain);
                    }
                    let mut guard = temp_hwnd.lock().unwrap();
                    if guard.0 == 0 {
                        let class_name: Vec<u16> = "STATIC\0".encode_utf16().collect();
                        let hwnd = unsafe {
                            windows_sys::Win32::UI::WindowsAndMessaging::CreateWindowExW(
                                0,
                                class_name.as_ptr(),
                                std::ptr::null(),
                                windows_sys::Win32::UI::WindowsAndMessaging::WS_OVERLAPPEDWINDOW,
                                0,
                                0,
                                128,
                                64,
                                std::ptr::null_mut(),
                                std::ptr::null_mut(),
                                std::ptr::null_mut(),
                                std::ptr::null(),
                            )
                        } as isize;
                        if hwnd == 0 {
                            return Err("CreateWindowExW failed for fallback test HWND".to_owned());
                        }
                        guard.0 = hwnd;
                    }
                    let hwnd = guard.0;
                    drop(guard);

                    desc.alpha_mode = DXGI_ALPHA_MODE::DXGI_ALPHA_MODE_UNSPECIFIED;
                    if let Ok(Some(swap_chain)) = unsafe {
                        factory.create_swap_chain_for_hwnd(
                            Some(device),
                            hwnd,
                            desc,
                            std::ptr::null_mut(),
                            None,
                        )
                    } {
                        return Ok(swap_chain);
                    }
                    desc.swap_effect = DXGI_SWAP_EFFECT::DXGI_SWAP_EFFECT_DISCARD;
                    match unsafe {
                        factory.create_swap_chain_for_hwnd(
                            Some(device),
                            hwnd,
                            desc,
                            std::ptr::null_mut(),
                            None,
                        )
                    } {
                        Ok(Some(swap_chain)) => Ok(swap_chain),
                        Ok(None) => Err("CreateSwapChainForHwnd returned no swap chain".to_owned()),
                        Err(error) => {
                            if error.0 as u32
                                == DXGI_ERROR::DXGI_ERROR_NOT_CURRENTLY_AVAILABLE.0
                            {
                                unavailable.store(true, Ordering::Relaxed);
                            }
                            Err(format!("CreateSwapChainForHwnd fallback failed: {error}"))
                        }
                    }
                })
            },
        );
        surface.set_present_sync_interval(0);

        let gl_surface = surface
            .try_get_surface_kind(TypeId::of::<dyn IGlPlatformSurface>())
            .and_then(|any| any.downcast_ref::<Rc<dyn IGlPlatformSurface>>().cloned())
            .expect("SwapChainGlSurface exposes IGlPlatformSurface");

        let target = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            gl_surface.create_gl_render_target(&context)
        })) {
            Ok(target) => target,
            Err(_payload) if dxgi_unavailable.load(Ordering::Relaxed) => {
                // Non-interactive Windows Session 0 (e.g., OpenSSH / headless service) forbids
                // DXGI swap-chain creation (DXGI_ERROR_NOT_CURRENTLY_AVAILABLE). We still verified
                // ANGLE D3D11 startup, IDXGIFactory2 resolution, and custom factory invocation.
                assert_eq!(factory_calls.load(Ordering::Relaxed), 1);
                surface.dispose_swap_chain();
                IPlatformGraphicsContext::dispose(&*context);
                return;
            }
            Err(payload) => std::panic::resume_unwind(payload),
        };
        assert_eq!(factory_calls.load(Ordering::Relaxed), 1);
        assert_eq!(swap_chain_callbacks.load(Ordering::Relaxed), 1);

        // Draw frame 1 at 128x64.
        let scene = RenderTargetSceneInfo::new(
            PixelSize::new(128, 64),
            1.0,
            CompositionTransparencyLevel::None,
        );
        let session = target.try_begin_draw(&scene).expect("frame 1 begin_draw");
        assert_eq!(session.size(), PixelSize::new(128, 64));
        assert_eq!(session.scaling(), 1.0);
        session.dispose();

        // Out-of-sync scene size reports NotReady instead of corrupting the target.
        let stale = RenderTargetSceneInfo::new(
            PixelSize::new(300, 200),
            1.0,
            CompositionTransparencyLevel::None,
        );
        assert!(target.try_begin_draw(&stale).is_err());

        // Resize host to 256x128 and draw frame 2.
        width.store(256, Ordering::Relaxed);
        height.store(128, Ordering::Relaxed);
        let resized = RenderTargetSceneInfo::new(
            PixelSize::new(256, 128),
            1.0,
            CompositionTransparencyLevel::None,
        );
        let session2 = target.try_begin_draw(&resized).expect("frame 2 begin_draw after resize");
        assert_eq!(session2.size(), PixelSize::new(256, 128));
        session2.dispose();

        target.dispose();
        surface.dispose_swap_chain();
        IPlatformGraphicsContext::dispose(&*context);
    }
}
