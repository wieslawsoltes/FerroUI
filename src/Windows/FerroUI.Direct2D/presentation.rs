use crate::{
    bitmap::Bitmap,
    ffi::{self, Owned},
};
use ferroui_rendering_contracts::{
    platform::{surfaces::IPlatformRenderSurface, *},
    PixelSize, RenderTargetCorruptedError, RenderTargetNotReadyError, Vector,
};
use std::{
    any::{Any, TypeId},
    cell::RefCell,
    rc::Rc,
    sync::Arc,
};

pub struct Context {
    generation: u64,
}
impl Context {
    pub fn new() -> Self {
        Self {
            generation: crate::device_generation(),
        }
    }
}
impl IOptionalFeatureProvider for Context {
    fn try_get_feature(&self, kind: TypeId) -> Option<Rc<dyn Any>> {
        if kind == TypeId::of::<dyn IExternalObjectsRenderInterfaceContextFeature>() {
            let feature: Rc<dyn IExternalObjectsRenderInterfaceContextFeature> =
                Rc::new(crate::external_objects::ExternalObjects {
                    generation: self.generation,
                });
            Some(Rc::new(feature))
        } else {
            None
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SurfaceHandleKind {
    Hwnd,
    CoreWindow,
}

fn classify_handle_descriptor(descriptor: Option<&str>) -> Option<SurfaceHandleKind> {
    match descriptor {
        Some("CoreWindow") => Some(SurfaceHandleKind::CoreWindow),
        Some("HWND") | None => Some(SurfaceHandleKind::Hwnd),
        _ => None,
    }
}

fn handle(
    surface: &dyn IPlatformRenderSurface,
) -> Option<(Rc<dyn INativePlatformHandleSurface>, SurfaceHandleKind)> {
    let h = surface
        .try_get_surface_kind(TypeId::of::<dyn INativePlatformHandleSurface>())?
        .downcast_ref::<Rc<dyn INativePlatformHandleSurface>>()
        .cloned()?;
    let kind = classify_handle_descriptor(h.handle_descriptor())?;
    (h.handle() != 0).then_some((h, kind))
}
impl IPlatformRenderInterfaceContext for Context {
    fn public_features(&self) -> std::collections::HashMap<TypeId, Rc<dyn Any>> {
        let kind = TypeId::of::<dyn IExternalObjectsRenderInterfaceContextFeature>();
        std::collections::HashMap::from([(kind, self.try_get_feature(kind).unwrap())])
    }
    fn create_render_target(
        &self,
        surfaces: &[Arc<dyn IPlatformRenderSurface>],
    ) -> Rc<dyn IRenderTarget> {
        let (surface, kind) = surfaces
            .iter()
            .find_map(|s| handle(&**s))
            .expect("Direct2D requires a Windows HWND or CoreWindow surface");
        // A window that is gone, or a device that cannot be created, gives a target without a
        // native window: it reports itself corrupted and presents nothing.
        let raw_window = match kind {
            SurfaceHandleKind::Hwnd => unsafe { ffi::d2_window(surface.handle()) },
            SurfaceHandleKind::CoreWindow => {
                unsafe { ffi::d2_window_core_window(surface.handle()) }
            }
        };
        let window = unsafe { Owned::try_new(raw_window) }.unwrap_or_default();
        Rc::new(Target {
            surface,
            window: Rc::new(window),
            bitmap: RefCell::new(None),
        })
    }
    fn create_offscreen_render_target(
        &self,
        size: PixelSize,
        scaling: Vector,
        _: bool,
    ) -> Rc<dyn IDrawingContextLayerImpl> {
        Rc::new(Bitmap::new(size, scaling * 96.))
    }
    fn is_lost(&self) -> bool {
        let current = crate::device_generation();
        current == 0 || current != self.generation
    }
    fn max_offscreen_render_target_pixel_size(&self) -> Option<PixelSize> {
        Some(PixelSize::new(16384, 16384))
    }
    fn is_ready_to_create_render_target(
        &self,
        surfaces: &[Arc<dyn IPlatformRenderSurface>],
    ) -> bool {
        surfaces.iter().any(|s| {
            s.is_ready()
                && handle(&**s).is_some_and(|(h, _)| h.size().width > 0 && h.size().height > 0)
        })
    }
    fn trim_memory(&self, level: MemoryTrimLevel) {
        if matches!(level, MemoryTrimLevel::Background | MemoryTrimLevel::Critical) {
            crate::drawing::trim_path_cache();
            crate::fonts::trim_font_caches();
            #[cfg(feature = "media3d")]
            crate::scene3d::trim_caches();
        }
        let native_level = match level {
            MemoryTrimLevel::Idle => 0,
            MemoryTrimLevel::Background => 1,
            MemoryTrimLevel::Critical => 2,
        };
        unsafe { ffi::d2_trim_memory(native_level) };
    }
    fn dispose(&self) {
        self.trim_memory(MemoryTrimLevel::Critical);
    }
}
/// Whether a scene of `scene` pixels matches a window of `window` pixels up to one pixel of
/// logical-to-physical rounding.
fn scene_fits_window(scene: PixelSize, window: PixelSize) -> bool {
    (scene.width - window.width).abs() <= 1 && (scene.height - window.height).abs() <= 1
}

struct Target {
    surface: Rc<dyn INativePlatformHandleSurface>,
    window: Rc<Owned>,
    bitmap: RefCell<Option<Bitmap>>,
}
pub(crate) fn compositor_drawing(
    bitmap: &Bitmap,
    finished: Option<Box<dyn FnOnce()>>,
) -> Box<dyn IDrawingContextImpl> {
    // The compositor supplies a transform in device pixels, including DPI.
    // RenderTargetBitmap's immediate path applies its own logical-to-pixel scale.
    Box::new(bitmap.drawing(false, finished))
}
impl IRenderTarget for Target {
    fn properties(&self) -> RenderTargetProperties {
        RenderTargetProperties {
            retains_previous_frame_contents: true,
            is_suitable_for_direct_rendering: true,
            ..Default::default()
        }
    }

    /// Defers frames whose scene size does not match the current HWND client size (beyond one
    /// pixel of rounding): `CreateSwapChainForComposition` requires `DXGI_SCALING_STRETCH`, so
    /// presenting a stale-size buffer during live resize would stretch it across the resized
    /// window (cooperative resize).
    fn try_create_drawing_context(
        &self,
        scene: &RenderTargetSceneInfo,
    ) -> Result<
        (
            Box<dyn IDrawingContextImpl>,
            RenderTargetDrawingContextProperties,
        ),
        RenderTargetError,
    > {
        if self.window.0.is_null() {
            return Err(RenderTargetCorruptedError::new().into());
        }
        match unsafe { ffi::d2_window_state(self.window.0) } {
            -1 => return Err(RenderTargetCorruptedError::new().into()),
            0 => return Err(RenderTargetNotReadyError::new().into()),
            _ => {}
        }
        let window_size = self.surface.size();
        if window_size.width <= 0
            || window_size.height <= 0
            || !scene_fits_window(scene.size, window_size)
        {
            return Err(RenderTargetNotReadyError::new().into());
        }
        Ok(self.create_drawing_context(scene))
    }
    fn create_drawing_context(
        &self,
        scene: &RenderTargetSceneInfo,
    ) -> (
        Box<dyn IDrawingContextImpl>,
        RenderTargetDrawingContextProperties,
    ) {
        if !self.window.0.is_null() {
            unsafe { ffi::d2_window_frame_begin(self.window.0) };
        }
        let mut stored = self.bitmap.borrow_mut();
        // A frame whose surface the device lost holds nothing of the frame before: it is not
        // reported as retained, and the scene is drawn whole into a new surface.
        let retained = stored.as_ref().is_some_and(|b| {
            b.pixel_size() == scene.size
                && b.dpi() == Vector::new(scene.scaling * 96., scene.scaling * 96.)
                && !b.is_corrupted()
        });
        if !retained {
            *stored = Some(Bitmap::new(
                scene.size,
                Vector::new(scene.scaling * 96., scene.scaling * 96.),
            ));
        }
        let bitmap = stored.as_ref().unwrap().clone();
        let output = bitmap.clone();
        let window = self.window.clone();
        let done = Box::new(move || {
            // A frame that failed to draw (a device lost in the middle of it) is not shown: the
            // window keeps the frame before, and the next frame is drawn whole. A window the
            // device lost answers -1 here and reports itself corrupted in
            // `platform_render_target_state`, which makes the renderer create the target again.
            if window.0.is_null() || output.is_corrupted() {
                return;
            }
            output.context(|p| unsafe {
                ffi::d2_present(window.0, p);
            })
        });
        (
            compositor_drawing(&bitmap, Some(done)),
            RenderTargetDrawingContextProperties {
                previous_frame_is_retained: retained,
            },
        )
    }
    fn platform_render_target_state(&self) -> PlatformRenderTargetState {
        if self.window.0.is_null() {
            return PlatformRenderTargetState::CORRUPTED;
        }
        match unsafe { ffi::d2_window_state(self.window.0) } {
            -1 => PlatformRenderTargetState::CORRUPTED,
            0 => PlatformRenderTargetState::NOT_READY_TRY_LATER,
            _ => PlatformRenderTargetState::READY,
        }
    }
    fn dispose(&self) {
        self.bitmap.borrow_mut().take();
        if !self.window.0.is_null() {
            unsafe { ffi::d2_window_dispose(self.window.0) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{classify_handle_descriptor, scene_fits_window, SurfaceHandleKind};
    use ferroui_rendering_contracts::PixelSize;

    #[test]
    fn classify_handle_descriptor_accepts_hwnd_and_core_window() {
        assert_eq!(
            classify_handle_descriptor(Some("HWND")),
            Some(SurfaceHandleKind::Hwnd)
        );
        assert_eq!(
            classify_handle_descriptor(None),
            Some(SurfaceHandleKind::Hwnd)
        );
        assert_eq!(
            classify_handle_descriptor(Some("CoreWindow")),
            Some(SurfaceHandleKind::CoreWindow)
        );
        assert_eq!(classify_handle_descriptor(Some("SwapChainPanel")), None);
        assert_eq!(classify_handle_descriptor(Some("XID")), None);
    }

    #[test]
    fn scene_fits_window_allows_rounding_and_rejects_stale_resize_sizes() {
        let window = PixelSize::new(1400, 1000);
        assert!(scene_fits_window(PixelSize::new(1400, 1000), window));
        assert!(scene_fits_window(PixelSize::new(1399, 1001), window));
        assert!(scene_fits_window(PixelSize::new(1401, 999), window));
        assert!(!scene_fits_window(PixelSize::new(1200, 1000), window));
        assert!(!scene_fits_window(PixelSize::new(1400, 998), window));
        assert!(!scene_fits_window(PixelSize::new(1600, 1100), window));
    }
}
