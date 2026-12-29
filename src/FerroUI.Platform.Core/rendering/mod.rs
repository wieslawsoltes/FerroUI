//! Core render loop, render timers, adaptive frame pacing, and owned-disposable contracts.

#[cfg(not(target_family = "wasm"))]
mod auto_reset_event;
mod default_render_timer;
mod frame_pacer;
mod i_render_loop;
mod i_render_loop_task;
mod i_render_timer;
mod owned_disposable;
mod render_loop;
#[cfg(not(target_family = "wasm"))]
mod sleep_loop_render_timer;
#[cfg(not(target_family = "wasm"))]
mod thread_proxy_render_timer;
mod ui_thread_render_timer;

pub use default_render_timer::{DefaultRenderTimer, DefaultRenderTimerImpl, RenderTimerSubscription};
pub use frame_pacer::{
    FramePacer, InputRateTracker, HIGH_INPUT_RATE_HZ, INPUT_RATE_WINDOW, INTERVAL_120_HZ, INTERVAL_30_HZ,
    INTERVAL_60_HZ, PROMOTION_KEEP_ALIVE,
};
pub use i_render_loop::{IRenderLoop, SharedCompositorClock};
pub use i_render_loop_task::IRenderLoopTask;
pub use i_render_timer::{IRenderTimer, RenderTimerTick};
pub use owned_disposable::{OwnedDisposable, OwnedDisposableValue};
pub use render_loop::{DefaultRenderLoop, RenderLoop};
#[cfg(not(target_family = "wasm"))]
pub use sleep_loop_render_timer::SleepLoopRenderTimer;
#[cfg(not(target_family = "wasm"))]
pub use thread_proxy_render_timer::ThreadProxyRenderTimer;
pub use ui_thread_render_timer::UiThreadRenderTimer;
