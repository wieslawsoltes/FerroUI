//! Standalone retained-mode visual tree, render-data recording, dirty-rect,
//! animation, expression, effect, and hit-testing compositor for FerroUI.
//!
//! Strict ADR-1 Layer 2 crate: depends only on Layer 0–1 contract crates
//! (`ferroui-system`, `ferroui-geometry`, `ferroui-platform-core`,
//! `ferroui-graphics-contracts`, `ferroui-rendering-contracts`,
//! `ferroui-windowing-contracts`) with zero dependency on `ferroui-base`,
//! `ferroui-controls`, renderer backends, or windowing backends.

pub use ferroui_geometry::{
    CornerRadius, Matrix, PixelPoint, PixelRect, PixelSize, PixelVector, Point, Rect, RelativePoint, RelativeRect,
    RelativeScalar, RelativeUnit, RenderTargetCorruptedError, RenderTargetNotReadyError, RoundedRect, Size, Thickness,
    Vector, Vector3D,
};
pub use ferroui_graphics_contracts::frames;
pub use ferroui_graphics_contracts::platform::CompositionTransparencyLevel;
pub use ferroui_rendering_contracts::pixel_region::{self, PixelRegion, PixelRegionOp};
pub use ferroui_rendering_contracts::rendering::composition::overlay_slicing;
pub use ferroui_rendering_contracts::{media, numerics};

pub(crate) use ferroui_platform_core::{
    diagnostics, logging, perf_count, refuse, refusal, start_time, threading, unless_refused, utilities, FerroLocator,
    LocatorExtensions,
};
pub(crate) use ferroui_rendering_contracts::{reactive, rendering};
pub(crate) use ferroui_system::ferro_thread_local;

/// Combined platform contracts (rendering + windowing) for internal compositor modules.
pub(crate) mod platform {
    pub use ferroui_rendering_contracts::platform::*;
    pub use ferroui_windowing_contracts::platform::{IPlatformSettings, PlatformThemeVariant};
}

/// Ensures compositor-level hooks in `ferroui-rendering-contracts` (such as
/// custom effect graph painting) are registered before first use.
pub fn ensure_compositor_hooks() {
    static INIT: std::sync::Once = std::sync::Once::new();
    INIT.call_once(|| {
        effects::install_custom_effect_graph_hooks();
        ferroui_rendering_contracts::rendering::composition::effects::register_custom_effect_graph_painter(
            effects::push_custom_effect_graph_impl,
            effects::pop_custom_effect_graph_impl,
        );
    });
}

pub mod acrylic_effect;
pub mod animations;
pub mod brushes;
pub mod drawing;
pub mod easings;
pub mod effects;
pub mod expressions;
pub mod generated;
pub mod hit_testing;
pub mod interactions;
pub mod material_policy;
pub mod opaque_owner;
pub mod resource_hooks;
pub mod server;
pub mod simulation;
pub mod system_backdrops;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
pub mod transport;
pub mod webgpu_texture;

mod composition_batch;
mod composition_cache_mode;
mod composition_clip;
mod composition_custom_visual;
mod composition_custom_visual_handler;
mod composition_draw_item;
mod composition_draw_list_visual;
mod composition_drawing_surface;
mod composition_experimental_acrylic_visual;
mod composition_external_memory;
mod composition_geometry;
mod composition_gradient_stop;
mod composition_interop;
mod composition_light;
mod composition_object;
mod composition_object_impls;
mod composition_options;
mod composition_property_set;
mod composition_shape;
mod composition_shape_factories;
mod composition_solid_color_visual;
mod composition_surface;
mod composition_surface_visual;
mod composition_target;
mod composition_view_box;
mod composition_visual_surface;
mod composition_visual_winui;
mod composition_winui_enums;
mod composition_winui_factories;
mod composition_winui_layer_factories;
mod compositor;
mod compositor_factories;
mod container_visual;
mod drop_shadow;
mod enums;
#[cfg(any(test, feature = "frame-capture"))]
mod frame_capture;
mod frame_observation;
mod i_composition_object_host;
mod i_composition_surface;
mod i_composition_target_debug_events;
mod i_compositor_serializable;
mod item_blocks;
mod item_runs;
mod item_scopes;
mod layer_visual;
mod loaded_image_surface;
mod markup_shims;
mod matrix_utils;
mod redirect_visual;
mod render_interface_feature;
mod shape_visual;
mod sprite_visual;
mod theme_shadow_visual;
mod visual;
mod visual_collection;

pub use acrylic_effect::{
    acrylic_effect, acrylic_effect_with_source, compile_acrylic_wgsl_graph, compile_liquid_glass_wgsl_graph,
    compile_mica_wgsl_graph, luminosity_color, tint_opacity_modifier, AcrylicBrushBackgroundSource,
    ACRYLIC_BLUR_AMOUNT, ACRYLIC_FALLBACK_CROSS_FADE, ACRYLIC_NOISE_OPACITY, NOISE_ASSET_PNG,
};
pub use animations::{
    AnimationController, AnimationControllerProgressBehavior, BooleanKeyFrameAnimation, ColorKeyFrameAnimation,
    CompositionColorSpace, DoubleKeyFrameAnimation, NaturalMotionAnimation, QuaternionKeyFrameAnimation,
    RelativePointKeyFrameAnimation, RelativeScalarKeyFrameAnimation, ScalarKeyFrameAnimation,
    ScalarNaturalMotionAnimation, SpringScalarNaturalMotionAnimation, SpringVector2NaturalMotionAnimation,
    SpringVector3NaturalMotionAnimation, Vector2KeyFrameAnimation, Vector2NaturalMotionAnimation,
    Vector3DKeyFrameAnimation, Vector3KeyFrameAnimation, Vector3NaturalMotionAnimation, Vector4KeyFrameAnimation,
    VectorKeyFrameAnimation,
};
pub use brushes::{
    CompositionBackdropBrush, CompositionBrush, CompositionConicGradientBrush, CompositionEffectBrush,
    CompositionGradientBrush, CompositionHostBackdropBrush, CompositionLinearGradientBrush, CompositionMaskBrush,
    CompositionNineGridBrush, CompositionRadialGradientBrush, CompositionSolidColorBrush, CompositionSurfaceBrush,
    GradientStopList, GradientStopSource, IntoGradientStops, XamlBrushChanges,
};
pub use composition_batch::{
    AnimationCompletion, BatchCompletionGuard, CompositionBatchCompletedEventArgs, CompositionBatchTypes,
    CompositionCommitBatch, CompositionScopedBatch,
};
pub use composition_cache_mode::{CompositionBitmapCache, CompositionCacheMode};
pub use composition_clip::{CompositionClip, GeometricClip, InsetClip, RectangleClip};
pub use composition_custom_visual::CompositionCustomVisual;
pub use composition_custom_visual_handler::{CompositionCustomVisualHandler, ICompositionCustomVisualHandler};
pub use composition_draw_item::{CompositionDrawItem, DrawItemList, HitPass, NotedChanges, ReplacedEntries};
pub use composition_draw_list_visual::{CompositionDrawListVisual, ICompositionDrawListVisualExtension};
pub use composition_drawing_surface::CompositionDrawingSurface;
pub use composition_experimental_acrylic_visual::CompositionExperimentalAcrylicVisual;
pub use composition_external_memory::{
    CompositionGpuImportedImageSynchronizationCapabilities, ICompositionGpuImportedObject, ICompositionGpuInterop,
    ICompositionImportableSharedGpuContextImage, ICompositionImportableSharedGpuContextObject,
    ICompositionImportableSharedGpuContextSemaphore, ICompositionImportedGpuImage, ICompositionImportedGpuSemaphore,
};
pub use composition_geometry::{
    CompositionEllipseGeometry, CompositionGeometry, CompositionLineGeometry, CompositionPath, CompositionPathGeometry,
    CompositionRectangleGeometry, CompositionRoundedRectangleGeometry,
};
pub use composition_gradient_stop::CompositionGradientStop;
pub use composition_interop::{
    CompositionGpuImportedObjectBase, CompositionImportedGpuImage, CompositionImportedGpuSemaphore, CompositionInterop,
    IServerGpuImportedObject, ServerGpuImportedObjectBase, ServerImportedGpuImage, ServerImportedGpuSemaphore,
};
pub use composition_light::{
    AmbientLight, CompositionLight, DistantLight, PointLight, SpotLight, VisualUnorderedCollection,
};
pub use composition_object::{AsCompositionObject, CompositionObject, ICompositionObjectAnimations};
pub use composition_options::CompositionOptions;
pub use composition_property_set::{CompositionGetValueStatus, CompositionPropertySet};
pub use composition_shape::{
    CompositionContainerShape, CompositionShape, CompositionShapeCollection, CompositionSpriteShape,
    CompositionStrokeCap, CompositionStrokeLineJoin,
};
pub use composition_solid_color_visual::CompositionSolidColorVisual;
pub use composition_surface::CompositionSurface;
pub use composition_surface_visual::CompositionSurfaceVisual;
pub use composition_target::{holder_passes, CompositionHitTarget, CompositionTarget, HitFilters};
pub use composition_view_box::CompositionViewBox;
pub use composition_visual_surface::CompositionVisualSurface;
pub use composition_winui_enums::{
    CompositionBackfaceVisibility, CompositionBorderMode, CompositionCompositeMode, CompositionMappingMode,
};
pub use compositor::{
    register_default_compositor_scheduler, CompositionVisualSnapshotError, Compositor, ICompositorScheduler,
    LocalFuture, RenderContextState, ServerJobError, ServerJobTask, SharedCompositorClock,
    StandaloneCompositorScheduler,
};
pub use container_visual::CompositionContainerVisual;
pub use drop_shadow::DropShadow;
pub use effects::{
    CompositionEffectFactory, CompositionEffectFactoryError, CompositionEffectFactoryLoadStatus,
    CompositionEffectSourceParameter,
};
pub use enums::{
    CompositionBitmapInterpolationMode, CompositionBlendMode, CompositionDropShadowSourcePolicy,
    CompositionGradientExtendMode, CompositionStretch, CompositionTileMode,
};
#[cfg(any(test, feature = "frame-capture"))]
pub use frame_capture::{compare_framebuffers, FrameCaptureError, FrameCaptureErrorKind, FrameComparison};
pub use frame_observation::CompositionFrameStatus;
pub use hit_testing::GpuSpatialHitTester;
pub use i_composition_object_host::{ICompositionObject, ICompositionObjectHost, PendingAnimations};
pub use i_composition_surface::ICompositionSurface;
pub use i_composition_target_debug_events::ICompositionTargetDebugEvents;
pub use i_compositor_serializable::ICompositorSerializable;
pub use item_scopes::{ItemClip, ScopedItem, NO_SCOPE};
#[cfg(any(test, feature = "test-probes"))]
#[doc(hidden)]
pub use compositor::WRITTEN_FOR_TESTS;
#[cfg(any(test, feature = "testing"))]
pub use container_visual::HIT_TEST_AABB_TREE_THRESHOLD;
pub use layer_visual::LayerVisual;
pub use loaded_image_surface::{LoadedImageSourceLoadStatus, LoadedImageSurface};
pub use material_policy::MaterialPolicy;
pub use matrix_utils::MatrixUtils;
pub use opaque_owner::{register_opaque_owner_hooks, OpaqueOwnerHooks, OpaqueOwnerSlot};
pub use overlay_slicing::{
    INativeOverlaySurface, INativeOverlaySurfaceProvider, NativeHostSliceEntry, NativeOverlayMode,
    OverlayAccessibilityNode, OverlayFramePlan, OverlayHitTestResult, OverlayHoverTransition, OverlayInputRouter,
    OverlaySlicePlanner, OverlayTargetCoordinator, OverlayTilePlan, OverlayVisualCandidate,
};
pub use redirect_visual::RedirectVisual;
pub use render_interface_feature::RenderInterfaceFeature;
pub use resource_hooks::{
    register_mutable_resource_hooks, BrushCompositionExt, GradientStopCompositionExt, MutableResourceHooks,
};
#[doc(hidden)]
pub use server::AdornedPlace;
pub use server::RenderSurfaces;
pub use shape_visual::ShapeVisual;
pub use simulation::{
    CompositionSimulationContext, CompositionSimulationHandle, CompositionSimulationHost, HarmonicEffectDriver,
    ICompositionSimulation, ISimulationLease, ISimulationTarget, ISimulationVisual, SimulationEffectUpdate,
    SimulationFrame, SimulationId, SimulationMode, SimulationPropertyState, SimulationStepResult,
    SimulationVisualPatch,
};
pub use sprite_visual::SpriteVisual;
pub use system_backdrops::portable_backdrop_wgsl_graph;
pub use theme_shadow_visual::ThemeShadowVisual;
pub use visual::CompositionVisual;
pub use visual_collection::CompositionVisualCollection;
pub use webgpu_texture::{
    CompositionWebGpuTexture, WebGpuExternalColorSpace, WebGpuExternalHandleKind, WebGpuExternalPixelFormat,
    WebGpuExternalSyncMode, WebGpuExternalTextureDescriptor, WebGpuExternalTextureLease,
    MAX_WEBGPU_EXTERNAL_TEXTURE_SIDE,
};

#[cfg(test)]
mod composition_batch_tests;
#[cfg(test)]
mod composition_property_set_tests;
#[cfg(test)]
mod object_size_tests;
#[cfg(test)]
pub(crate) mod test_compositor;
