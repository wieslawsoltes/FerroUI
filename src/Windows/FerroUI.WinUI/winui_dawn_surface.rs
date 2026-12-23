//! WinUI 3 `ISwapChainPanelNative` Dawn surface bridge (`wgpu::SurfaceSourceSwapChainPanel`, #2417).
//!
//! Wraps a WinUI 3 `SwapChainPanel`'s native `ISwapChainPanelNative*` handle into an
//! [`IDawnPlatformSurface`] (backed by `ferroui_win32::dawn::Win32DawnSurface`) with
//! thread-safe panel sizing/scaling, inverse composition scale matrix computation, and
//! UI-thread `DispatcherQueue` marshaling for `SetSwapChain`.

use ferroui_base::platform::surfaces::IPlatformRenderSurface;
use ferroui_base::PixelSize;
use ferroui_dawn::{
    DawnError, DawnSurfaceAcquireError, DawnSurfaceConfiguration, DawnTextureFormat, DawnTextureInfo,
    IDawnPlatformGraphicsContext, IDawnPlatformSurface,
};
use ferroui_win32::dawn::{Win32DawnCompositionBinding, Win32DawnSurface, Win32DawnSurfaceHooks};
use ferroui_win32::Win32CompositionMode;
use std::any::{Any, TypeId};
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

/// Computes the 2D inverse composition scale `(1 / scale_x, 1 / scale_y)` applied to a
/// `SwapChainPanel` DXGI swapchain (`IDXGISwapChain2::SetMatrixTransform`) so pixel-sized
/// buffers map 1:1 onto WinUI DIPs without blurry scaling.
pub fn compute_panel_inverse_scale(scale_x: f64, scale_y: f64) -> Option<(f32, f32)> {
    if !scale_x.is_finite() || !scale_y.is_finite() || scale_x <= 0.0 || scale_y <= 0.0 {
        return None;
    }
    Some(((1.0 / scale_x) as f32, (1.0 / scale_y) as f32))
}

/// Callback invoked on the WinUI UI thread (via `DispatcherQueue`) whenever a Dawn swapchain
/// pointer must be attached or detached on `ISwapChainPanelNative::SetSwapChain`.
pub type SwapChainPanelMarshaller = Arc<dyn Fn(isize) + Send + Sync>;

/// Tracks swapchain attachment state and `DispatcherQueue` marshaling for a WinUI 3
/// `SwapChainPanel` Dawn surface.
pub struct WinUIDawnSwapChainAttachment {
    panel_native_ptr: AtomicUsize,
    attached_swap_chain: AtomicUsize,
    scale_x_bits: AtomicU64,
    scale_y_bits: AtomicU64,
    detached: AtomicBool,
    marshal_set_swap_chain: Option<SwapChainPanelMarshaller>,
}

impl WinUIDawnSwapChainAttachment {
    /// Creates an attachment descriptor for `panel_native_ptr` (`ISwapChainPanelNative*`).
    pub fn new(panel_native_ptr: usize, marshal_set_swap_chain: Option<SwapChainPanelMarshaller>) -> Arc<Self> {
        Arc::new(Self {
            panel_native_ptr: AtomicUsize::new(panel_native_ptr),
            attached_swap_chain: AtomicUsize::new(0),
            scale_x_bits: AtomicU64::new(1.0f64.to_bits()),
            scale_y_bits: AtomicU64::new(1.0f64.to_bits()),
            detached: AtomicBool::new(false),
            marshal_set_swap_chain,
        })
    }

    /// Raw `ISwapChainPanelNative*` address (`0` once detached).
    pub fn panel_native_ptr(&self) -> usize {
        if self.detached.load(Ordering::Acquire) {
            0
        } else {
            self.panel_native_ptr.load(Ordering::Acquire)
        }
    }

    /// Updates cached XAML composition scales (`CompositionScaleX`, `CompositionScaleY`).
    pub fn set_composition_scale(&self, scale_x: f64, scale_y: f64) {
        if scale_x.is_finite() && scale_x > 0.0 {
            self.scale_x_bits.store(scale_x.to_bits(), Ordering::Release);
        }
        if scale_y.is_finite() && scale_y > 0.0 {
            self.scale_y_bits.store(scale_y.to_bits(), Ordering::Release);
        }
    }

    /// Current inverse scale transform `(1 / scale_x, 1 / scale_y)` for `IDXGISwapChain2`.
    pub fn inverse_scale(&self) -> (f32, f32) {
        let sx = f64::from_bits(self.scale_x_bits.load(Ordering::Acquire));
        let sy = f64::from_bits(self.scale_y_bits.load(Ordering::Acquire));
        compute_panel_inverse_scale(sx, sy).unwrap_or((1.0, 1.0))
    }

    /// Marshals `ISwapChainPanelNative::SetSwapChain(swap_chain_ptr)` onto the panel's
    /// `DispatcherQueue` (no-op if the same pointer is already attached).
    pub fn attach_swap_chain(&self, swap_chain_ptr: isize) {
        if self.detached.load(Ordering::Acquire) {
            return;
        }
        let prev = self.attached_swap_chain.swap(swap_chain_ptr as usize, Ordering::AcqRel);
        if prev != swap_chain_ptr as usize {
            if let Some(marshal) = &self.marshal_set_swap_chain {
                marshal(swap_chain_ptr);
            }
        }
    }

    /// Currently attached `IDXGISwapChain*` pointer address (`0` when detached).
    pub fn attached_swap_chain(&self) -> usize {
        self.attached_swap_chain.load(Ordering::Acquire)
    }

    /// Detaches any attached swapchain by marshaling `SetSwapChain(null)` and clears the panel
    /// pointer. Idempotent.
    pub fn detach(&self) {
        if self.detached.swap(true, Ordering::AcqRel) {
            return;
        }
        let prev = self.attached_swap_chain.swap(0, Ordering::AcqRel);
        if prev != 0 {
            if let Some(marshal) = &self.marshal_set_swap_chain {
                marshal(0);
            }
        }
        self.panel_native_ptr.store(0, Ordering::Release);
    }
}

/// Dawn render surface bound to a WinUI 3 `SwapChainPanel` (`ISwapChainPanelNative`, #2417).
///
/// Exposes [`IDawnPlatformSurface`] (with `Win32DawnCompositionBinding::SwapChainPanel`) and
/// forwards `resize`, `set_composition_scale`, device-loss recovery, and UI-thread swapchain
/// detachment cleanly across threads.
pub struct WinUIDawnSurface {
    inner: Arc<Win32DawnSurface>,
    attachment: Arc<WinUIDawnSwapChainAttachment>,
}

impl WinUIDawnSurface {
    /// Creates a new WinUI Dawn surface for `panel_native_ptr` (`ISwapChainPanelNative*`).
    pub fn new(
        panel_native_ptr: usize,
        size: PixelSize,
        scale_x: f64,
        scale_y: f64,
        marshal_set_swap_chain: Option<SwapChainPanelMarshaller>,
        hooks: Option<Arc<dyn Win32DawnSurfaceHooks>>,
    ) -> Arc<Self> {
        let attachment = WinUIDawnSwapChainAttachment::new(panel_native_ptr, marshal_set_swap_chain);
        attachment.set_composition_scale(scale_x, scale_y);
        let inner = Win32DawnSurface::with_hooks(
            Win32DawnCompositionBinding::SwapChainPanel { panel_native_ptr },
            Win32CompositionMode::WinUIComposition,
            size,
            scale_x,
            hooks,
            None,
        );
        Arc::new(Self { inner, attachment })
    }

    /// Returns the underlying [`WinUIDawnSwapChainAttachment`] controller.
    pub fn attachment(&self) -> &Arc<WinUIDawnSwapChainAttachment> {
        &self.attachment
    }

    /// Returns the underlying [`Win32DawnSurface`].
    pub fn win32_surface(&self) -> &Arc<Win32DawnSurface> {
        &self.inner
    }

    /// Updates the panel's physical pixel dimensions and composition scale factors.
    pub fn resize_panel(&self, size: PixelSize, scale_x: f64, scale_y: f64) {
        self.attachment.set_composition_scale(scale_x, scale_y);
        self.inner.resize(size, scale_x);
    }

    /// Signals a DXGI / Dawn device loss so the next configure recreates the panel swapchain.
    pub fn mark_device_lost(&self) {
        self.inner.mark_device_lost();
    }
}

const _: fn() = || {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<WinUIDawnSurface>();
    assert_send_sync::<WinUIDawnSwapChainAttachment>();
};

impl IPlatformRenderSurface for WinUIDawnSurface {
    fn is_ready(&self) -> bool {
        self.attachment.panel_native_ptr() != 0 && self.inner.is_ready()
    }

    fn try_get_surface_kind(&self, kind: TypeId) -> Option<Rc<dyn Any>> {
        if kind == TypeId::of::<dyn IDawnPlatformSurface>() {
            let view: Rc<dyn IDawnPlatformSurface> = Rc::new(WinUIDawnSurfaceView {
                inner: self.inner.clone(),
                attachment: self.attachment.clone(),
            });
            return Some(Rc::new(view));
        }
        None
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

struct WinUIDawnSurfaceView {
    inner: Arc<Win32DawnSurface>,
    attachment: Arc<WinUIDawnSwapChainAttachment>,
}

impl IPlatformRenderSurface for WinUIDawnSurfaceView {
    fn is_ready(&self) -> bool {
        self.attachment.panel_native_ptr() != 0 && self.inner.is_ready()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IDawnPlatformSurface for WinUIDawnSurfaceView {
    fn scaling(&self) -> f64 {
        self.inner.scaling()
    }

    fn size(&self) -> PixelSize {
        self.inner.size()
    }

    fn preferred_format(&self) -> DawnTextureFormat {
        self.inner.preferred_format()
    }

    fn is_y_flipped(&self) -> bool {
        self.inner.is_y_flipped()
    }

    fn surface_handle(&self) -> *mut c_void {
        self.inner.surface_handle()
    }

    fn configure(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
        config: &DawnSurfaceConfiguration,
    ) -> Result<(), DawnError> {
        self.inner.configure(context, config)
    }

    fn acquire_next_texture(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
    ) -> Result<DawnTextureInfo, DawnSurfaceAcquireError> {
        self.inner.acquire_next_texture(context)
    }

    fn present(&self, context: &dyn IDawnPlatformGraphicsContext) -> Result<(), DawnError> {
        self.inner.present(context)
    }

    fn dispose(&self) {
        self.attachment.detach();
        self.inner.dispose();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_dawn::try_get_dawn_platform_surface;
    use std::sync::Mutex;

    #[test]
    fn panel_inverse_scale_and_dispatcher_marshaling_lifecycle() {
        assert_eq!(compute_panel_inverse_scale(2.0, 2.0), Some((0.5, 0.5)));
        assert_eq!(compute_panel_inverse_scale(1.5, 1.25), Some((1.0 / 1.5_f32, 0.8)));
        assert_eq!(compute_panel_inverse_scale(0.0, 1.0), None);
        assert_eq!(compute_panel_inverse_scale(f64::NAN, 1.0), None);

        let calls = Arc::new(Mutex::new(Vec::<isize>::new()));
        let calls_cb = calls.clone();
        let surface = WinUIDawnSurface::new(
            0xCAFE_BABE,
            PixelSize::new(1600, 900),
            2.0,
            2.0,
            Some(Arc::new(move |ptr| calls_cb.lock().unwrap().push(ptr))),
            None,
        );
        assert!(surface.is_ready());
        assert_eq!(
            surface.win32_surface().binding(),
            Win32DawnCompositionBinding::SwapChainPanel { panel_native_ptr: 0xCAFE_BABE }
        );
        assert_eq!(surface.attachment().inverse_scale(), (0.5, 0.5));

        surface.attachment().attach_swap_chain(0x1111);
        // Re-attaching the same swapchain pointer is a no-op.
        surface.attachment().attach_swap_chain(0x1111);
        surface.resize_panel(PixelSize::new(1920, 1080), 1.25, 1.25);
        assert_eq!(surface.attachment().inverse_scale(), (0.8, 0.8));

        let dawn_surface = try_get_dawn_platform_surface(&*surface).expect("exposes IDawnPlatformSurface");
        assert_eq!(dawn_surface.size(), PixelSize::new(1920, 1080));
        assert_eq!(dawn_surface.scaling(), 1.25);
        assert_eq!(dawn_surface.preferred_format(), DawnTextureFormat::Bgra8Unorm);

        dawn_surface.dispose();
        assert!(!surface.is_ready());
        assert_eq!(surface.attachment().panel_native_ptr(), 0);
        assert_eq!(*calls.lock().unwrap(), vec![0x1111, 0]);
    }
}
