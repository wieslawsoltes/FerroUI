use crate::dawn_options::surface_factory_of;
use crate::{
    try_get_dawn_platform_surface, try_get_dawn_render_target_surface, DawnCompositeAlphaMode,
    DawnError, DawnPlatformSpecificOptions, DawnPresentMode, DawnSurfaceRenderTarget,
    IDawnContextExternalObjectsFeature, IDawnDevice, IDawnPlatformGraphicsContext,
    IDawnRenderTarget, IDawnSurfacePlatformSurfaceFactory,
};
use ferroui_rendering_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_rendering_contracts::platform::{IOptionalFeatureProvider, IPlatformGraphicsContext};
use ferroui_rendering_contracts::reactive::IDisposable;
use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;

/// Graphics context backed by an [`IDawnDevice`], exposing Dawn surface factories, external
/// object import features, and render target creation.
///
/// Mirrors `VulkanContext` in `ferroui-vulkan`. Bound to the render thread that created it.
pub struct DawnContext {
    device: Arc<dyn IDawnDevice>,
    surface_factory: Option<Arc<dyn IDawnSurfacePlatformSurfaceFactory>>,
    external_objects_feature: RefCell<Option<Rc<dyn IDawnContextExternalObjectsFeature>>>,
    present_mode: DawnPresentMode,
    alpha_mode: DawnCompositeAlphaMode,
    disposed: Cell<bool>,
    this: Weak<DawnContext>,
}

impl DawnContext {
    /// Creates a new [`DawnContext`] wrapping `device` and the platform options.
    pub fn new(
        device: Arc<dyn IDawnDevice>,
        platform_options: &DawnPlatformSpecificOptions,
    ) -> Result<Rc<Self>, DawnError> {
        Self::with_surface_options(
            device,
            platform_options,
            DawnPresentMode::Fifo,
            DawnCompositeAlphaMode::Auto,
        )
    }

    /// Creates a new [`DawnContext`] with explicit surface presentation and alpha defaults.
    pub fn with_surface_options(
        device: Arc<dyn IDawnDevice>,
        platform_options: &DawnPlatformSpecificOptions,
        present_mode: DawnPresentMode,
        alpha_mode: DawnCompositeAlphaMode,
    ) -> Result<Rc<Self>, DawnError> {
        let (surface_factory, external_objects_feature) = {
            let lock = device.lock();
            let surface_factory = surface_factory_of(&platform_options.platform_features);
            let device_features: &dyn IOptionalFeatureProvider = &*device;
            let external = device_features.try_get::<dyn IDawnContextExternalObjectsFeature>();
            lock.dispose();
            (surface_factory, external)
        };

        Ok(Rc::new_cyclic(|this| Self {
            device,
            surface_factory,
            external_objects_feature: RefCell::new(external_objects_feature),
            present_mode,
            alpha_mode,
            disposed: Cell::new(false),
            this: this.clone(),
        }))
    }

    fn this(&self) -> Rc<dyn IDawnPlatformGraphicsContext> {
        self.this
            .upgrade()
            .expect("a DawnContext that is being called must still be alive")
    }
}

impl IOptionalFeatureProvider for DawnContext {
    fn try_get_feature(&self, feature_type: TypeId) -> Option<Rc<dyn Any>> {
        if feature_type == TypeId::of::<dyn IDawnPlatformGraphicsContext>() {
            let this: Rc<dyn IDawnPlatformGraphicsContext> = self.this.upgrade()?;
            return Some(Rc::new(this));
        }

        if feature_type == TypeId::of::<dyn IDawnContextExternalObjectsFeature>() {
            let feature = self.external_objects_feature.borrow().clone()?;
            return Some(Rc::new(feature));
        }

        if feature_type == TypeId::of::<dyn IDawnSurfacePlatformSurfaceFactory>() {
            let factory = self.surface_factory.clone()?;
            return Some(Rc::new(factory));
        }

        self.device.try_get_feature(feature_type)
    }
}

impl IPlatformGraphicsContext for DawnContext {
    fn poll_pending_gpu_work(&self) -> bool {
        if self.is_lost() {
            return false;
        }
        self.device.poll()
    }

    fn has_pending_resource_retirement(&self) -> bool {
        if self.is_lost() {
            return false;
        }
        self.device.poll()
    }

    fn is_lost(&self) -> bool {
        self.disposed.get() || self.device.is_lost()
    }

    fn ensure_current(&self) -> Rc<dyn IDisposable> {
        self.device.lock()
    }

    fn dispose(&self) {
        if self.disposed.replace(true) {
            return;
        }
        self.external_objects_feature.borrow_mut().take();
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IDawnPlatformGraphicsContext for DawnContext {
    fn device(&self) -> Arc<dyn IDawnDevice> {
        self.device.clone()
    }

    fn create_render_target(
        &self,
        surfaces: &[Arc<dyn IPlatformRenderSurface>],
    ) -> Rc<dyn IDawnRenderTarget> {
        let this = self.this();
        for surf in surfaces {
            if let Some(render_target_surface) = try_get_dawn_render_target_surface(&**surf) {
                return render_target_surface.create_render_target(&this);
            }

            let dawn_surface = if let Some(surface) = try_get_dawn_platform_surface(&**surf) {
                surface
            } else if let Some(factory) = self
                .surface_factory
                .as_ref()
                .filter(|factory| factory.can_render_to_surface(self, surf))
            {
                factory.create_surface(self, surf)
            } else {
                continue;
            };

            return Rc::new(DawnSurfaceRenderTarget::new(
                dawn_surface,
                this,
                self.present_mode,
                self.alpha_mode,
            ));
        }

        panic!(
            "{}",
            DawnError::new("Unable to find a suitable Dawn platform surface")
        );
    }
}
