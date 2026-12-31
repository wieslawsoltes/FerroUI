//! The surface of the window: a flip-model DXGI swap chain of the
//! `CoreWindow`, on the Direct3D 11 device of ANGLE, whose back buffer
//! ANGLE wraps as an EGL surface (docs/porting/uwp-xbox.md, section 3.3).
//!
//! The surface is the one of the swap chain panel of the WinUI integration
//! (`ferroui_win32::open_gl::angle::SwapChainGlSurface`), given a function
//! that creates the swap chain for the window
//! (`IDXGIFactory2::CreateSwapChainForCoreWindow`) instead of a composition
//! swap chain. ANGLE never sees the window.
//!
//! **Threads.** `CoreWindow` is not agile, so the swap chain is created on
//! the UI thread, which owns the window: the host renders on the UI thread
//! (`UiThreadRenderTimer`, section 3.4 of the document), and the function
//! finds the window in the thread-local state of the host. Called on
//! another thread it fails with a message that says so, rather than touch
//! the window from there. The resize of the buffers, the presentation and
//! the release of the swap chain happen on the same thread.

use std::sync::atomic::{AtomicU64, Ordering};

/// The size of the swap chain in pixels for a window of `width` by
/// `height` effective pixels at `scale` physical pixels per effective
/// pixel: rounded, and at least one pixel each way (DXGI refuses zero).
pub(crate) fn pixel_size(width: f64, height: f64, scale: f64) -> (i32, i32) {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let side = |value: f64| {
        let pixels = (value * scale).round();
        if pixels.is_finite() && pixels >= 1.0 {
            pixels.min(16384.0) as i32
        } else {
            1
        }
    };
    (side(width), side(height))
}

/// The size of the window in effective pixels and the scale of the
/// display, shared with the functions the surface calls (which are `Send`
/// and `Sync`); written on the UI thread when the window or the display
/// changes.
#[derive(Default)]
pub(crate) struct WindowMetrics {
    width: AtomicU64,
    height: AtomicU64,
    scale: AtomicU64,
}

impl WindowMetrics {
    pub(crate) fn new(width: f64, height: f64, scale: f64) -> WindowMetrics {
        let metrics = WindowMetrics::default();
        metrics.set_size(width, height);
        metrics.set_scale(scale);
        metrics
    }

    pub(crate) fn set_size(&self, width: f64, height: f64) {
        self.width.store(width.to_bits(), Ordering::Relaxed);
        self.height.store(height.to_bits(), Ordering::Relaxed);
    }

    pub(crate) fn set_scale(&self, scale: f64) {
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        self.scale.store(scale.to_bits(), Ordering::Relaxed);
    }

    /// The size in effective pixels.
    pub(crate) fn size(&self) -> (f64, f64) {
        (
            f64::from_bits(self.width.load(Ordering::Relaxed)),
            f64::from_bits(self.height.load(Ordering::Relaxed)),
        )
    }

    pub(crate) fn scale(&self) -> f64 {
        f64::from_bits(self.scale.load(Ordering::Relaxed))
    }

    pub(crate) fn pixel_size(&self) -> (i32, i32) {
        let (width, height) = self.size();
        pixel_size(width, height, self.scale())
    }
}

/// The slot of `IDXGIDevice3::Trim` in its vtable: `IUnknown` (3),
/// `IDXGIObject` (4), `IDXGIDevice` (5), `IDXGIDevice1` (2) and
/// `IDXGIDevice2` (3) come before it.
pub(crate) const TRIM_SLOT: usize = 3 + 4 + 5 + 2 + 3;

/// Platform handle descriptor for direct `CoreWindow` swap-chain backends (e.g. `ferroui-direct2d`).
pub const CORE_WINDOW_DESCRIPTOR: &str = "CoreWindow";

#[cfg(windows)]
pub use imp::trim_graphics_device;
#[cfg(windows)]
pub(crate) use imp::{create_core_window_native_surface, create_surface, set_window, trim_device, CoreWindowNativeSurface};

#[cfg(windows)]
mod imp {
    use super::{WindowMetrics, CORE_WINDOW_DESCRIPTOR, TRIM_SLOT};
    use crate::uwp_log;
    use ferroui_base::PixelSize;
    use ferroui_microcom::{ComPtr, Guid, IUnknown, Interface};
    use ferroui_rendering_contracts::platform::surfaces::IPlatformRenderSurface;
    use ferroui_rendering_contracts::platform::{INativePlatformHandleSurface, IPlatformHandle};
    use ferroui_win32::direct_x::{
        IDXGIFactory2, IDXGISwapChain1, DXGI_ALPHA_MODE, DXGI_SCALING, DXGI_SWAP_CHAIN_DESC1,
    };
    use ferroui_win32::open_gl::angle::SwapChainGlSurface;
    use std::any::{Any, TypeId};
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use std::sync::Arc;

    /// `IDXGIDevice3` (dxgi1_3.h).
    const IDXGI_DEVICE3_GUID: Guid = Guid::new(
        0x6007_896c,
        0x3244,
        0x4afd,
        [0xbf, 0x18, 0xa6, 0xd3, 0xbe, 0xda, 0x50, 0x23],
    );

    ferroui_base::ferro_thread_local! {
        /// The window the swap chain is created for: the window of the
        /// view of this thread (`framework_view.rs` sets it).
        static WINDOW: RefCell<Option<ComPtr<crate::interop::ICoreWindow>>> = const { RefCell::new(None) };
        /// The DXGI device of the last swap chain, for the trim of a
        /// suspension. Only the device is kept: a reference to the swap
        /// chain would keep it alive past a lost device, and a window has
        /// one swap chain at a time.
        static DEVICE: RefCell<Option<ComPtr<IUnknown>>> = const { RefCell::new(None) };
    }

    /// Sets the window of the thread the swap chain is created for.
    pub(crate) fn set_window(window: Option<ComPtr<crate::interop::ICoreWindow>>) {
        WINDOW.with(|slot| *slot.borrow_mut() = window);
    }

    /// Creates the swap chain of the window of the calling thread on the
    /// device of ANGLE: flip model (the surface's flip sequential), BGRA8,
    /// two buffers, alpha ignored (a window has no premultiplied alpha), the
    /// size the surface asks for, stretched when the window and the
    /// buffers differ for a frame.
    fn create_swap_chain_for_window(
        factory: &IDXGIFactory2,
        device: &IUnknown,
        desc: &mut DXGI_SWAP_CHAIN_DESC1,
    ) -> Result<ComPtr<IDXGISwapChain1>, String> {
        let Some(window) = WINDOW.try_with(|slot| slot.borrow().clone()).ok().flatten() else {
            return Err("The swap chain of the CoreWindow is created on the UI thread, which owns the window: \
                        this thread has no window (the host renders on the UI thread)"
                .to_owned());
        };
        desc.alpha_mode = DXGI_ALPHA_MODE::DXGI_ALPHA_MODE_IGNORE;
        desc.scaling = DXGI_SCALING::DXGI_SCALING_STRETCH;
        let window: &IUnknown = &window;
        // SAFETY: the description is the surface's, which lives through the
        // call; the device and the window are live objects; no output is
        // restricted.
        let swap_chain = unsafe {
            factory.create_swap_chain_for_core_window(Some(device), Some(window), desc, None)
        }
        .map_err(|error| format!("IDXGIFactory2::CreateSwapChainForCoreWindow failed: {error}"))?
        .ok_or_else(|| {
            "IDXGIFactory2::CreateSwapChainForCoreWindow returned no swap chain".to_owned()
        })?;
        uwp_log::info(&format!(
            "created the swap chain of the window: {} x {} pixels, {} buffers, flip model",
            desc.width, desc.height, desc.buffer_count
        ));

        let mut device3 = std::ptr::null_mut::<c_void>();
        // SAFETY: a live object, an identifier of this frame and the place
        // of one pointer.
        let hr = unsafe { device.query_interface_raw(&IDXGI_DEVICE3_GUID, &mut device3) };
        // SAFETY: a successful query answers with a counted reference.
        let device3 = (hr == 0)
            .then(|| unsafe { ComPtr::<IUnknown>::from_raw(device3.cast()) })
            .flatten();
        if device3.is_none() {
            uwp_log::warn(&format!(
                "the device has no IDXGIDevice3 (0x{hr:08X}): a suspension will not trim it"
            ));
        }
        let _ = DEVICE.try_with(|slot| *slot.borrow_mut() = device3);
        Ok(swap_chain)
    }

    /// Direct `CoreWindow` handle surface (`"CoreWindow"`) for native DXGI swap-chain renderers
    /// such as `ferroui-direct2d` that call `IDXGIFactory2::CreateSwapChainForCoreWindow`.
    pub(crate) struct CoreWindowNativeSurface {
        window_raw: Arc<AtomicIsize>,
        metrics: Arc<WindowMetrics>,
    }

    impl CoreWindowNativeSurface {
        pub(crate) fn invalidate(&self) {
            self.window_raw.store(0, Ordering::Release);
        }
    }

    struct NativeCoreWindowHandle {
        surface: Arc<CoreWindowNativeSurface>,
    }

    impl IPlatformHandle for NativeCoreWindowHandle {
        fn handle(&self) -> isize {
            self.surface.window_raw.load(Ordering::Acquire)
        }

        fn handle_descriptor(&self) -> Option<&str> {
            Some(CORE_WINDOW_DESCRIPTOR)
        }

        fn as_any(&self) -> &(dyn Any + 'static) {
            self
        }
    }

    impl IPlatformRenderSurface for NativeCoreWindowHandle {
        fn try_get_surface_kind(&self, kind: TypeId) -> Option<Rc<dyn Any>> {
            self.surface.try_get_surface_kind(kind)
        }

        fn is_ready(&self) -> bool {
            self.handle() != 0
        }

        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    impl INativePlatformHandleSurface for NativeCoreWindowHandle {
        fn size(&self) -> PixelSize {
            let (w, h) = self.surface.metrics.pixel_size();
            PixelSize::new(w, h)
        }

        fn scaling(&self) -> f64 {
            self.surface.metrics.scale()
        }
    }

    impl IPlatformHandle for CoreWindowNativeSurface {
        fn handle(&self) -> isize {
            self.window_raw.load(Ordering::Acquire)
        }

        fn handle_descriptor(&self) -> Option<&str> {
            Some(CORE_WINDOW_DESCRIPTOR)
        }

        fn as_any(&self) -> &(dyn Any + 'static) {
            self
        }
    }

    impl IPlatformRenderSurface for CoreWindowNativeSurface {
        fn try_get_surface_kind(&self, kind: TypeId) -> Option<Rc<dyn Any>> {
            if kind != TypeId::of::<dyn INativePlatformHandleSurface>() {
                return None;
            }
            let handle: Rc<dyn INativePlatformHandleSurface> = Rc::new(NativeCoreWindowHandle {
                surface: Arc::new(Self {
                    window_raw: self.window_raw.clone(),
                    metrics: self.metrics.clone(),
                }),
            });
            Some(Rc::new(handle) as Rc<dyn Any>)
        }

        fn is_ready(&self) -> bool {
            self.window_raw.load(Ordering::Acquire) != 0
        }

        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    pub(crate) fn create_core_window_native_surface(
        window: &crate::interop::ICoreWindow,
        metrics: Arc<WindowMetrics>,
    ) -> Arc<CoreWindowNativeSurface> {
        let unknown: &IUnknown = window;
        let raw = unknown.as_raw() as isize;
        uwp_log::info("created direct CoreWindow native handle surface");
        Arc::new(CoreWindowNativeSurface {
            window_raw: Arc::new(AtomicIsize::new(raw)),
            metrics,
        })
    }

    /// The surface the top-level renders into, over the metrics of the
    /// window.
    pub(crate) fn create_surface(metrics: Arc<WindowMetrics>) -> Arc<SwapChainGlSurface> {
        let size = metrics.clone();
        let scaling = metrics;
        SwapChainGlSurface::with_swap_chain_factory(
            Arc::new(move || {
                let (width, height) = size.pixel_size();
                PixelSize::new(width, height)
            }),
            Arc::new(move || scaling.scale()),
            // The window shows its swap chain by itself: nothing to set.
            Arc::new(|_swap_chain| {}),
            Arc::new(create_swap_chain_for_window),
        )
    }

    /// `IDXGIDevice3::Trim` of the device of the swap chain: the driver
    /// frees the memory it keeps for the application, as a suspended
    /// application should (the system terminates suspended applications by
    /// the memory they hold). The context of ANGLE is not cleared first: its
    /// state is ANGLE's, and the trim keeps what is in use.
    pub(crate) fn trim_device() {
        let Some(device) = DEVICE.try_with(|slot| slot.borrow().clone()).ok().flatten() else {
            return;
        };
        trim_dxgi_device3(&device);
    }

    /// Trims a renderer-owned D3D11 device at suspension.
    pub fn trim_graphics_device(device: &IUnknown) {
        let mut raw = std::ptr::null_mut();
        // SAFETY: the query uses the IID of IDXGIDevice3 and a writable out pointer.
        let hr = unsafe { device.query_interface_raw(&IDXGI_DEVICE3_GUID, &mut raw) };
        if hr == 0 {
            // SAFETY: QueryInterface transferred a counted reference of this interface.
            if let Some(device3) = unsafe { ComPtr::<IUnknown>::from_raw(raw.cast()) } {
                trim_dxgi_device3(&device3);
            }
        }
    }

    fn trim_dxgi_device3(device: &IUnknown) {
        let this = device.as_raw().cast::<c_void>();
        // SAFETY: the pointer is a live `IDXGIDevice3` (the query for that
        // interface answered with it), whose vtable has `Trim` at the slot
        // named above, with this signature.
        unsafe {
            let vtable = *this.cast::<*const *const c_void>();
            let trim: unsafe extern "system" fn(*mut c_void) =
                std::mem::transmute(*vtable.add(TRIM_SLOT));
            trim(this);
        }
        uwp_log::info("IDXGIDevice3::Trim");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_size_in_pixels_is_the_size_in_effective_pixels_times_the_scale() {
        assert_eq!((1920, 1080), pixel_size(1920.0, 1080.0, 1.0));
        assert_eq!((3840, 2160), pixel_size(1920.0, 1080.0, 2.0));
        assert_eq!((1920, 1080), pixel_size(960.0, 540.0, 2.0));
        // Rounded, at least one pixel, and a scale that is not usable is one.
        assert_eq!((1441, 811), pixel_size(960.6, 540.4, 1.5));
        assert_eq!((1, 1), pixel_size(0.0, -4.0, 1.0));
        assert_eq!((800, 600), pixel_size(800.0, 600.0, 0.0));
        assert_eq!((800, 600), pixel_size(800.0, 600.0, f64::NAN));
    }

    #[test]
    fn the_metrics_keep_the_size_and_the_scale() {
        let metrics = WindowMetrics::new(1920.0, 1080.0, 1.5);
        assert_eq!((1920.0, 1080.0), metrics.size());
        assert_eq!(1.5, metrics.scale());
        assert_eq!((2880, 1620), metrics.pixel_size());
        metrics.set_scale(-1.0);
        assert_eq!(1.0, metrics.scale());
    }

    #[test]
    fn trim_is_the_slot_of_the_system_header() {
        // dxgi1_3.h: IDXGIDevice3 has Trim after the 17 methods of its bases.
        assert_eq!(17, TRIM_SLOT);
    }
}
