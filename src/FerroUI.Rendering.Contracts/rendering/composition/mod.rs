//! Pure composition graphics, frames, effects, arena, and server-helper contracts.

pub mod drawing;
pub mod effects;
pub mod overlay_slicing;
pub mod server;

pub use ferroui_graphics_contracts::frames;
pub use ferroui_graphics_contracts::platform::{
    CompositionGpuImportedImageSynchronizationCapabilities, CompositionTransparencyLevel,
    ICompositionImportableSharedGpuContextImage, ICompositionImportableSharedGpuContextSemaphore,
};
pub use overlay_slicing::{
    INativeOverlaySurface, INativeOverlaySurfaceProvider, NativeHostSliceEntry, NativeOverlayMode,
    OverlayAccessibilityNode, OverlayFramePlan, OverlayHitTestResult, OverlayHoverTransition,
    OverlayInputRouter, OverlaySlicePlanner, OverlayTargetCoordinator, OverlayTilePlan,
    OverlayVisualCandidate,
};
