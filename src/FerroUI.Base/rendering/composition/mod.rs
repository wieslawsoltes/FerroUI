//! The composition renderer.
//!
//! Core retained-mode compositor types live in the standalone Layer 2 crate
//! `ferroui-compositor` and are re-exported here for full ADR-4 source
//! compatibility alongside the UI-layer adapters ([`CompositingRenderer`],
//! [`ElementComposition`], [`AlphaMask`], [`KeptCompositionVisuals`],
//! [`SimulationTarget`], [`SimulationVisualLease`], [`HarmonicWaveSimulation`],
//! and [`interactions::VisualInteractionSource`]).

pub use ferroui_compositor::{
    animations, brushes, drawing, effects, expressions, frames, generated, hit_testing, overlay_slicing, server,
    transport,
};
#[cfg(any(test, feature = "testing"))]
pub use ferroui_compositor::testing;

pub mod interactions;
pub mod system_backdrops;

mod adorners;
mod alpha_mask;
mod compositing_renderer;
mod element_composition_preview;
mod kept_composition_visuals;
mod simulation_lease;
mod ui_bridge;

// Re-export all core compositor types from `ferroui-compositor`.
#[doc(hidden)]
pub use ferroui_compositor::AdornedPlace;
pub(crate) use adorners::Adorners;
pub use ferroui_compositor::{
    holder_passes, AmbientLight, AnimationCompletion, AnimationController, AnimationControllerProgressBehavior,
    AsCompositionObject, BatchCompletionGuard, BooleanKeyFrameAnimation, ColorKeyFrameAnimation,
    CompositionBackdropBrush, CompositionBackfaceVisibility, CompositionBatchCompletedEventArgs, CompositionBatchTypes,
    CompositionBitmapCache, CompositionBitmapInterpolationMode, CompositionBlendMode, CompositionBorderMode,
    CompositionBrush, CompositionCacheMode, CompositionClip, CompositionColorSpace, CompositionCommitBatch,
    CompositionCompositeMode, CompositionConicGradientBrush, CompositionContainerShape, CompositionContainerVisual,
    CompositionCustomVisual, CompositionCustomVisualHandler, CompositionDrawItem, CompositionDrawingSurface,
    CompositionDropShadowSourcePolicy, CompositionEffectBrush, CompositionEffectFactory,
    CompositionEffectFactoryError, CompositionEffectFactoryLoadStatus, CompositionEffectSourceParameter,
    CompositionEllipseGeometry, CompositionFrameStatus, CompositionGeometry, CompositionGetValueStatus,
    CompositionGpuImportedImageSynchronizationCapabilities, CompositionGpuImportedObjectBase,
    CompositionGradientBrush, CompositionGradientExtendMode, CompositionGradientStop, CompositionHitTarget,
    CompositionHostBackdropBrush, CompositionImportedGpuImage, CompositionImportedGpuSemaphore, CompositionInterop,
    CompositionLight, CompositionLineGeometry, CompositionLinearGradientBrush, CompositionMappingMode,
    CompositionMaskBrush, CompositionNineGridBrush, CompositionObject, CompositionOptions, CompositionPath,
    CompositionPathGeometry, CompositionPropertySet, CompositionRadialGradientBrush, CompositionRectangleGeometry,
    CompositionRoundedRectangleGeometry, CompositionScopedBatch, CompositionShape, CompositionShapeCollection,
    CompositionSimulationContext, CompositionSimulationHandle, CompositionSolidColorBrush, CompositionSolidColorVisual,
    CompositionSpriteShape, CompositionStretch, CompositionStrokeCap, CompositionStrokeLineJoin, CompositionSurface,
    CompositionSurfaceBrush, CompositionSurfaceVisual, CompositionTarget, CompositionTileMode,
    CompositionTransparencyLevel, CompositionViewBox, CompositionVisual, CompositionVisualCollection,
    CompositionVisualSnapshotError, CompositionVisualSurface, Compositor, DistantLight, DoubleKeyFrameAnimation,
    DrawItemList, DropShadow, GeometricClip, GradientStopList, GradientStopSource, HarmonicEffectDriver, HitFilters,
    ICompositionCustomVisualHandler, ICompositionDrawListVisualExtension, ICompositionGpuImportedObject,
    ICompositionGpuInterop, ICompositionImportableSharedGpuContextImage, ICompositionImportableSharedGpuContextObject,
    ICompositionImportableSharedGpuContextSemaphore, ICompositionImportedGpuImage, ICompositionImportedGpuSemaphore,
    ICompositionObject, ICompositionObjectAnimations, ICompositionObjectHost, ICompositionSimulation,
    ICompositionSurface, ICompositionTargetDebugEvents, ICompositorScheduler, ICompositorSerializable,
    INativeOverlaySurface, INativeOverlaySurfaceProvider, IServerGpuImportedObject, ISimulationLease,
    ISimulationTarget, ISimulationVisual, InsetClip, IntoGradientStops, ItemClip, LayerVisual,
    LoadedImageSourceLoadStatus, LoadedImageSurface, LocalFuture, MatrixUtils, NativeHostSliceEntry,
    NativeOverlayMode, NaturalMotionAnimation, NotedChanges, OpaqueOwnerHooks, OpaqueOwnerSlot,
    OverlayAccessibilityNode, OverlayFramePlan, OverlayHitTestResult, OverlayHoverTransition, OverlayInputRouter,
    OverlaySlicePlanner, OverlayTargetCoordinator, OverlayTilePlan, OverlayVisualCandidate, PendingAnimations,
    PointLight, QuaternionKeyFrameAnimation, RectangleClip, RedirectVisual, RelativePointKeyFrameAnimation,
    RelativeScalarKeyFrameAnimation, RenderContextState, RenderInterfaceFeature, RenderSurfaces, ReplacedEntries,
    ScalarKeyFrameAnimation, ScalarNaturalMotionAnimation, ScopedItem, ServerGpuImportedObjectBase,
    ServerImportedGpuImage, ServerImportedGpuSemaphore, ServerJobError, ServerJobTask, ShapeVisual,
    SharedCompositorClock, SimulationEffectUpdate, SimulationFrame, SimulationId, SimulationMode,
    SimulationStepResult, SimulationVisualPatch, SpotLight, SpringScalarNaturalMotionAnimation,
    SpringVector2NaturalMotionAnimation, SpringVector3NaturalMotionAnimation, SpriteVisual,
    StandaloneCompositorScheduler, ThemeShadowVisual, Vector2KeyFrameAnimation, Vector2NaturalMotionAnimation,
    Vector3DKeyFrameAnimation, Vector3KeyFrameAnimation, Vector3NaturalMotionAnimation, Vector4KeyFrameAnimation,
    VectorKeyFrameAnimation, VisualUnorderedCollection,
};
#[cfg(any(test, feature = "testing"))]
pub use ferroui_compositor::{HIT_TEST_AABB_TREE_THRESHOLD, NO_SCOPE};
#[cfg(test)]
pub use ferroui_compositor::WRITTEN_FOR_TESTS;
#[cfg(any(test, feature = "frame-capture"))]
pub use ferroui_compositor::{compare_framebuffers, FrameCaptureError, FrameCaptureErrorKind, FrameComparison};

// UI-layer adapters & thin wrappers preserving exact `ferroui-base` APIs.
pub use alpha_mask::{AlphaMask, ALPHA_MASK_MAX_SIZE};
pub use compositing_renderer::CompositingRenderer;
pub use element_composition_preview::ElementComposition;
pub use kept_composition_visuals::KeptCompositionVisuals;
pub(crate) use kept_composition_visuals::{
    release_kept_composition_visuals, KeptComposition, KeptCompositionVisual,
};
pub use simulation_lease::{HarmonicWaveSimulation, SimulationTarget, SimulationVisualLease};
pub use ui_bridge::{
    CompositionDrawListVisual, CompositionExperimentalAcrylicVisual, LoadedImageSurfaceUriExt,
};
pub(crate) use ui_bridge::{
    owner_slot_for_visual, visual_from_owner_raw, CompositionDrawItemVisualExt, CompositionEntry,
    CompositionHitTargetVisualExt, OPAQUE_OWNER_HOOKS,
};

#[cfg(test)]
mod compositor_tests;
#[cfg(test)]
mod render_data_tests;
#[cfg(test)]
mod render_thread_tests;
#[cfg(test)]
mod composition_drawing_surface_tests;
#[cfg(test)]
pub(crate) mod test_compositor;
