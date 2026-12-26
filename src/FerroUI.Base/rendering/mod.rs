//! Rendering contracts: the renderer of a visual tree and the presentation
//! source that hosts one.

pub mod composition;
pub use ferroui_rendering_contracts::rendering::primitive_batch;
pub mod scene3d;
pub mod scene_graph;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
pub use ferroui_rendering_contracts::rendering::utilities;

pub use primitive_batch::{
    replay_primitive_batches_default, rgba_f32_to_color, CustomDrawSlice, PaddedBool32, UiGlyphRunHeader,
    UiGlyphRunItem, UiPrimitiveBatch, UiQuad, UiShadow, UiSpriteHeader, UiSpriteItem, UI_PRIMITIVE_HAS_CLIP,
    UI_QUAD_HAS_BORDER, UI_QUAD_HAS_CLIP, UI_QUAD_HAS_FILL, UI_QUAD_IS_ROUNDED,
};

mod i_custom_hit_test;
mod i_hit_tester;
mod i_presentation_source;
mod i_renderer;
mod immediate_renderer;
mod managed_hit_tester;
mod native_render_scope;
mod scene_invalidated_event_args;
mod z_index_comparer;

pub use i_custom_hit_test::ICustomHitTest;
pub use i_hit_tester::IHitTester;
pub use i_presentation_source::IPresentationSource;
pub use i_renderer::IRenderer;
pub use immediate_renderer::ImmediateRenderer;
pub use managed_hit_tester::ManagedHitTester;
pub use scene_invalidated_event_args::SceneInvalidatedEventArgs;
pub use z_index_comparer::ZIndexComparer;

// ---- render loop / render timers / context manager ----
mod layout_pass_timing;
mod platform_render_interface_context_manager;
mod renderer_debug_overlays;
mod renderer_diagnostics;

pub use ferroui_graphics_contracts::platform::{
    ISwapchainImage, SwapchainBase, SwapchainImageFactory, SwapchainImagePresentStatus,
};
pub use ferroui_platform_core::rendering::{
    DefaultRenderLoop, DefaultRenderTimer, DefaultRenderTimerImpl, FramePacer, IRenderLoop, IRenderLoopTask,
    IRenderTimer, InputRateTracker, OwnedDisposable, OwnedDisposableValue, RenderLoop, RenderTimerSubscription,
    RenderTimerTick, SharedCompositorClock, UiThreadRenderTimer, HIGH_INPUT_RATE_HZ, INPUT_RATE_WINDOW,
    INTERVAL_120_HZ, INTERVAL_30_HZ, INTERVAL_60_HZ, PROMOTION_KEEP_ALIVE,
};
#[cfg(not(target_family = "wasm"))]
pub use ferroui_platform_core::rendering::{SleepLoopRenderTimer, ThreadProxyRenderTimer};
pub use ferroui_rendering_contracts::rendering::FirstFramePipelines;
pub use layout_pass_timing::LayoutPassTiming;
pub use platform_render_interface_context_manager::PlatformRenderInterfaceContextManager;
pub use renderer_debug_overlays::RendererDebugOverlays;
pub use renderer_diagnostics::RendererDiagnostics;
