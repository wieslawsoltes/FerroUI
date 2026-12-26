//! Direct Metal presentation. Drawing surfaces and retained layers stay on the GPU.
use crate::{bitmap::Bitmap, ffi};
use ferroui_rendering_contracts::{
    platform::{surfaces::*, *},
    PixelSize, RenderTargetCorruptedError, RenderTargetNotReadyError, Vector,
};
use ferroui_metal::{try_get_metal_surface, IMetalDevice, IMetalPlatformSurfaceRenderTarget};
use std::{
    any::{Any, TypeId},
    cell::RefCell,
    rc::Rc,
    sync::Arc,
};

pub struct MetalContext {
    device: Rc<dyn IMetalDevice>,
    generation: u64,
    external: Option<Rc<crate::external_objects::ExternalObjects>>,
}
impl MetalContext {
    pub fn new(graphics: Option<Rc<dyn IPlatformGraphicsContext>>) -> Result<Self, String> {
        // Install FerroUI's persistent Metal PSO archive & shader library hooks before Quartz
        // compiles its Metal pipelines so warm launches reuse cached GPU binaries.
        let _ = ferroui_metal::install_default_metal_libraries();
        let graphics = graphics.ok_or("No Metal graphics context is available")?;
        let device = graphics
            .try_get_feature(TypeId::of::<dyn IMetalDevice>())
            .and_then(|f| f.downcast_ref::<Rc<dyn IMetalDevice>>().cloned())
            .ok_or("The graphics context does not expose a Metal device")?;
        let generation = unsafe { ffi::qm_configure(device.device()) };
        if generation == 0 || unsafe { ffi::qm_attach_queue(device.command_queue()) == 0 } {
            return Err("Quartz could not initialize the Metal device".into());
        }
        static GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let external_generation = GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let external = device
            .try_get_feature(TypeId::of::<dyn ferroui_metal::IMetalExternalObjectsFeature>())
            .and_then(|f| {
                f.downcast_ref::<Rc<dyn ferroui_metal::IMetalExternalObjectsFeature>>()
                    .cloned()
            })
            .map(|inner| {
                Rc::new(crate::external_objects::ExternalObjects::new(
                    device.clone(),
                    external_generation,
                    generation,
                    inner,
                ))
            });
        Ok(Self {
            device,
            generation,
            external,
        })
    }
}
impl IOptionalFeatureProvider for MetalContext {
    fn try_get_feature(&self, kind: TypeId) -> Option<Rc<dyn Any>> {
        if kind == TypeId::of::<dyn IExternalObjectsHandleWrapRenderInterfaceContextFeature>() {
            return self.device.try_get_feature(kind);
        }
        if kind == TypeId::of::<dyn IExternalObjectsRenderInterfaceContextFeature>() {
            let external: Rc<dyn IExternalObjectsRenderInterfaceContextFeature> =
                self.external.clone()?;
            return Some(Rc::new(external));
        }
        None
    }
}
impl IPlatformRenderInterfaceContext for MetalContext {
    fn public_features(&self) -> std::collections::HashMap<TypeId, Rc<dyn Any>> {
        let mut features = std::collections::HashMap::new();
        let kind = TypeId::of::<dyn IExternalObjectsRenderInterfaceContextFeature>();
        if let Some(external) = self.try_get_feature(kind) {
            features.insert(kind, external);
        }
        features
    }

    fn is_ready_to_create_render_target(
        &self,
        surfaces: &[Arc<dyn IPlatformRenderSurface>],
    ) -> bool {
        surfaces
            .iter()
            .any(|s| s.is_ready() && try_get_metal_surface(&**s).is_some())
    }
    fn create_render_target(
        &self,
        surfaces: &[Arc<dyn IPlatformRenderSurface>],
    ) -> Rc<dyn IRenderTarget> {
        let Some(surface) = surfaces.iter().find_map(|s| try_get_metal_surface(&**s)) else {
            return Rc::new(crate::UnavailableTarget);
        };
        Rc::new(MetalTarget {
            target: surface.create_metal_render_target(self.device.clone()),
            device: self.device.clone(),
            frame: RefCell::new(None),
            generation: self.generation,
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
        self.device.is_lost() || unsafe { ffi::qm_is_lost(self.generation) != 0 }
    }
    fn max_offscreen_render_target_pixel_size(&self) -> Option<PixelSize> {
        Some(PixelSize::new(16384, 16384))
    }
    fn trim_memory(&self, level: MemoryTrimLevel) {
        let native_level = match level {
            MemoryTrimLevel::Idle => 0,
            MemoryTrimLevel::Background => 1,
            MemoryTrimLevel::Critical => 2,
        };
        if matches!(level, MemoryTrimLevel::Background | MemoryTrimLevel::Critical) {
            crate::drawing::trim_caches();
            crate::geometry::trim_caches();
        }
        if matches!(level, MemoryTrimLevel::Critical) {
            crate::fonts::trim_shape_cache();
        }
        unsafe { ffi::qm_trim_memory(self.generation, native_level) };
    }
    fn dispose(&self) {
        self.trim_memory(MemoryTrimLevel::Critical);
        unsafe { ffi::qm_finish_context(self.generation) }
    }
}
struct MetalTarget {
    target: Rc<dyn IMetalPlatformSurfaceRenderTarget>,
    device: Rc<dyn IMetalDevice>,
    frame: RefCell<Option<Bitmap>>,
    generation: u64,
}
impl MetalTarget {
    fn drawing_context(
        &self,
    ) -> Result<
        (
            Box<dyn IDrawingContextImpl>,
            RenderTargetDrawingContextProperties,
        ),
        RenderTargetError,
    > {
        if unsafe { ffi::qm_is_lost(self.generation) != 0 } {
            return Err(RenderTargetCorruptedError::new_with_message(
                "Quartz Metal device was lost.",
            )
            .into());
        }
        let state = self.target.state();
        if state.is_corrupted {
            return Err(RenderTargetCorruptedError::new().into());
        }
        if !state.is_ready {
            return Err(RenderTargetNotReadyError::new().into());
        }
        let session = self.target.begin_rendering();
        let size = session.size();
        let raw_texture = session.texture();
        if raw_texture.is_null() || size.width <= 0 || size.height <= 0 {
            session.dispose();
            return Err(RenderTargetNotReadyError::new_with_message(
                "The Metal surface has no drawable.",
            )
            .into());
        }
        // Keep a persistent offscreen Metal surface matching `(size, dpi)` across frames so the
        // compositor can perform dirty-rect incremental redraws instead of redrawing the entire
        // window on every tick, and so gradients/shaders do not copy the drawable to a private
        // texture on every draw. `qm_present` blits the retained surface to the swapchain drawable.
        let dpi = Vector::new(96., 96.) * session.scaling();
        let mut frame = self.frame.borrow_mut();
        let reused = frame.as_ref().is_some_and(|existing| {
            existing.pixel_size() == size && (existing.dpi().x - dpi.x).abs() < 1e-6 && (existing.dpi().y - dpi.y).abs() < 1e-6
        });
        if !reused {
            let bitmap = match Bitmap::try_new(size, dpi) {
                Ok(bitmap) => bitmap,
                Err(error) => {
                    session.dispose();
                    return Err(
                        RenderTargetCorruptedError::new_with_message(error.to_string()).into(),
                    );
                }
            };
            *frame = Some(bitmap);
        }
        let bitmap = frame.as_ref().unwrap().clone();
        let output = bitmap.clone();
        let device = self.device.clone();
        let done = Box::new(move || {
            let presented = output.context(|p| unsafe {
                ffi::qm_present(
                    p,
                    session.texture(),
                    device.command_queue(),
                    session.is_y_flipped() as i32,
                )
            });
            if presented == 0 {
                eprintln!("Quartz: Metal frame presentation failed");
            }
            session.dispose();
        });
        Ok((
            Box::new(bitmap.drawing(false, Some(done))) as Box<dyn IDrawingContextImpl>,
            RenderTargetDrawingContextProperties {
                previous_frame_is_retained: reused,
            },
        ))
    }
}
impl IRenderTarget for MetalTarget {
    fn properties(&self) -> RenderTargetProperties {
        RenderTargetProperties {
            retains_previous_frame_contents: true,
            is_suitable_for_direct_rendering: true,
            ..Default::default()
        }
    }
    fn clips_regions_per_draw(&self) -> bool {
        true
    }
    fn create_drawing_context(
        &self,
        scene: &RenderTargetSceneInfo,
    ) -> (
        Box<dyn IDrawingContextImpl>,
        RenderTargetDrawingContextProperties,
    ) {
        self.drawing_context()
            .unwrap_or_else(|_| crate::UnavailableTarget.create_drawing_context(scene))
    }
    fn try_create_drawing_context(
        &self,
        _: &RenderTargetSceneInfo,
    ) -> Result<
        (
            Box<dyn IDrawingContextImpl>,
            RenderTargetDrawingContextProperties,
        ),
        RenderTargetError,
    > {
        self.drawing_context()
    }
    fn platform_render_target_state(&self) -> PlatformRenderTargetState {
        if unsafe { ffi::qm_is_lost(self.generation) != 0 } {
            PlatformRenderTargetState::CORRUPTED
        } else {
            self.target.state()
        }
    }
    fn dispose(&self) {
        self.frame.borrow_mut().take();
        self.target.dispose();
    }
}
impl Drop for MetalTarget {
    fn drop(&mut self) {
        self.dispose();
    }
}
/// Cumulative GPU counters: surfaces, paint operations, image operations, presentations,
/// counted before draw batching (not physical encoder/dispatch counts),
/// explicit readbacks, image uploads, asynchronous command-buffer errors.
pub fn statistics() -> [u64; 7] {
    let mut result = [0; 7];
    unsafe { ffi::qm_statistics(result.as_mut_ptr(), result.len()) };
    result
}

/// Submitted Metal command buffers, including explicit diagnostic fences.
pub fn submission_count() -> u64 {
    let mut values = [0; 8];
    unsafe { ffi::qm_statistics(values.as_mut_ptr(), values.len()) };
    values[7]
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_rendering_contracts::rendering::composition::CompositionTransparencyLevel;
    use ferroui_metal::IMetalPlatformSurfaceRenderingSession;
    use std::cell::Cell;
    use std::ffi::c_void;

    struct DummyDevice;
    struct EmptyDisposable;
    impl ferroui_rendering_contracts::reactive::IDisposable for EmptyDisposable {
        fn dispose(&self) {}
    }
    impl IOptionalFeatureProvider for DummyDevice {
        fn try_get_feature(&self, _: TypeId) -> Option<Rc<dyn Any>> {
            None
        }
    }
    impl IPlatformGraphicsContext for DummyDevice {
        fn is_lost(&self) -> bool {
            false
        }
        fn ensure_current(&self) -> Rc<dyn ferroui_rendering_contracts::reactive::IDisposable> {
            Rc::new(EmptyDisposable)
        }
        fn dispose(&self) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
    }
    impl IMetalDevice for DummyDevice {
        fn device(&self) -> *mut c_void {
            std::ptr::null_mut()
        }
        fn command_queue(&self) -> *mut c_void {
            std::ptr::null_mut()
        }
    }

    struct NullSession;
    impl IMetalPlatformSurfaceRenderingSession for NullSession {
        fn texture(&self) -> *mut c_void {
            std::ptr::null_mut()
        }
        fn size(&self) -> PixelSize {
            PixelSize::new(0, 0)
        }
        fn scaling(&self) -> f64 {
            2.0
        }
        fn is_y_flipped(&self) -> bool {
            false
        }
        fn dispose(&self) {}
    }

    struct GatedTarget {
        state: Cell<PlatformRenderTargetState>,
        begun: Cell<u32>,
    }
    impl IPlatformRenderSurfaceRenderTarget for GatedTarget {
        fn state(&self) -> PlatformRenderTargetState {
            self.state.get()
        }
    }
    impl IMetalPlatformSurfaceRenderTarget for GatedTarget {
        fn begin_rendering(&self) -> Rc<dyn IMetalPlatformSurfaceRenderingSession> {
            self.begun.set(self.begun.get() + 1);
            Rc::new(NullSession)
        }
        fn dispose(&self) {}
    }

    #[test]
    fn metal_target_respects_platform_not_ready_and_null_drawable() {
        let gated = Rc::new(GatedTarget {
            state: Cell::new(PlatformRenderTargetState::NOT_READY_TRY_LATER),
            begun: Cell::new(0),
        });
        let target = MetalTarget {
            target: gated.clone(),
            device: Rc::new(DummyDevice),
            frame: RefCell::new(None),
            generation: 0,
        };
        let scene = RenderTargetSceneInfo::new(
            PixelSize::new(200, 120),
            2.0,
            CompositionTransparencyLevel::None,
        );
        // When `generation == 0` is not lost on an uninitialized renderer or when ready checks run:
        if unsafe { ffi::qm_is_lost(0) == 0 } {
            assert!(matches!(
                target.try_create_drawing_context(&scene),
                Err(RenderTargetError::NotReady(_))
            ));
            assert_eq!(0, gated.begun.get());

            gated.state.set(PlatformRenderTargetState::READY);
            assert!(matches!(
                target.try_create_drawing_context(&scene),
                Err(RenderTargetError::NotReady(_))
            ));
            assert_eq!(1, gated.begun.get());
        }
    }
}
