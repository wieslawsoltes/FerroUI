use super::ISkiaGpu;
use ferroui_base::platform::IPlatformGraphicsContext;
use std::rc::Rc;
use std::sync::{Arc, PoisonError, RwLock};

/// Options passed to an [`ISkiaGpuFactory`] when creating an [`ISkiaGpu`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SkiaGpuCreateOptions {
    /// Maximum GPU resource cache budget in bytes, when explicitly configured.
    pub max_resource_bytes: Option<i64>,
    /// Whether Ganesh backends should opt into stencil-based path rendering.
    pub use_stencil_buffers: Option<bool>,
}

/// Capabilities advertised by a registered [`ISkiaGpuFactory`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SkiaGpuFactoryCapabilities {
    /// Handles OpenGL / OpenGL ES / WebGL contexts.
    pub open_gl: bool,
    /// Handles Vulkan contexts.
    pub vulkan: bool,
    /// Handles Apple Metal devices.
    pub metal: bool,
    /// Handles Google Dawn / WebGPU contexts.
    pub dawn: bool,
    /// Uses Skia's Graphite backend.
    pub graphite: bool,
    /// Uses Skia's Ganesh backend.
    pub ganesh: bool,
}

/// Pluggable factory that wraps a platform graphics context into an [`ISkiaGpu`].
///
/// GPU driver crates (`ferroui-skia-graphite`, `ferroui-skia-dawn`, `ferroui-skia-ganesh`)
/// implement this trait and register their factories via [`register_gpu_factory`] (or pass them
/// explicitly to [`crate::PlatformRenderInterface::with_gpu_factories`]).
pub trait ISkiaGpuFactory: Send + Sync + 'static {
    /// Stable identifier used to deduplicate process-wide registrations.
    fn id(&self) -> &'static str;

    /// Dispatch priority when multiple factories match the same graphics context.
    /// Higher priorities run first (e.g. Graphite Dawn = 300, Graphite = 200, Ganesh = 100).
    fn priority(&self) -> i32 {
        100
    }

    /// Capabilities advertised by this factory.
    fn capabilities(&self) -> SkiaGpuFactoryCapabilities;

    /// Attempts to construct an [`ISkiaGpu`] for `graphics_context`.
    ///
    /// Returns `None` if this factory does not recognize the context type, if the configured
    /// [`crate::SkiaOptions`] defers to a lower-priority factory, or if GPU initialization falls
    /// back to another factory.
    fn try_create_gpu(
        &self,
        graphics_context: &Rc<dyn IPlatformGraphicsContext>,
        options: SkiaGpuCreateOptions,
    ) -> Option<Rc<dyn ISkiaGpu>>;
}

static GPU_FACTORIES: RwLock<Vec<Arc<dyn ISkiaGpuFactory>>> = RwLock::new(Vec::new());

/// Registers a process-wide [`ISkiaGpuFactory`].
///
/// Factories are deduplicated by [`ISkiaGpuFactory::id`] and kept sorted in descending
/// [`ISkiaGpuFactory::priority`] order.
pub fn register_gpu_factory(factory: Arc<dyn ISkiaGpuFactory>) {
    let mut factories = GPU_FACTORIES.write().unwrap_or_else(PoisonError::into_inner);
    if let Some(existing) = factories.iter_mut().find(|entry| entry.id() == factory.id()) {
        *existing = factory;
    } else {
        factories.push(factory);
    }
    factories.sort_by(|a, b| b.priority().cmp(&a.priority()).then_with(|| a.id().cmp(b.id())));
}

/// Returns a snapshot of all process-wide registered [`ISkiaGpuFactory`] instances in priority
/// order (highest priority first).
pub fn registered_gpu_factories() -> Vec<Arc<dyn ISkiaGpuFactory>> {
    GPU_FACTORIES.read().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Returns whether any process-wide registered [`ISkiaGpuFactory`] satisfies `predicate`.
pub fn has_gpu_factory(predicate: impl Fn(SkiaGpuFactoryCapabilities) -> bool) -> bool {
    GPU_FACTORIES
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .any(|factory| predicate(factory.capabilities()))
}
