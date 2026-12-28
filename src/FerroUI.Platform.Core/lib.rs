//! Standalone FerroUI platform-core contracts and runtime primitives.
//!
//! Exposes zero-`ferroui-controls` access to geometry, native `!Send` task executors,
//! [`Dispatcher`], [`RenderLoop`], [`FramePacer`], [`Logger`], and unified
//! `raw-window-handle` 0.6 platform handles ([`IPlatformHandle`], [`PlatformHandle`],
//! [`PlatformRawHandle`]).

pub use ferroui_geometry as geometry;
pub use ferroui_geometry::{
    CornerRadius, Matrix, PixelPoint, PixelRect, PixelSize, Point, Rect, RelativePoint, RelativeRect, RelativeUnit,
    RenderTargetCorruptedError, RenderTargetNotReadyError, RoundedRect, Size, Thickness, Vector,
};

pub use ferroui_system::task::{
    self, snapshot_channel, AbortHandle, BackgroundExecutor, Canceled, FirstPoll, ForegroundExecutor, JoinError,
    JoinHandle, Runnable, Schedule, Shared, SnapshotReceiver, SnapshotRecvFuture, SnapshotSendFuture, SnapshotSender,
    Task, TryRecvError, TrySendError,
};

pub use ferroui_base::logging::{self, ILogSink, LogArea, LogEventLevel, Logger, ParametrizedLogger};
pub use ferroui_base::platform::{
    default_raw_display_handle, default_raw_window_handle, DefaultPlatformSettings,
    INativeControlHostDestroyableControlHandle, IPlatformHandle, IPlatformSettings, IPlatformThreadingInterface,
    IRuntimePlatform, PlatformColorValues, PlatformHandle, PlatformRawHandle, PlatformThemeVariant,
    PlatformTimerHandle, ThermalState,
};
#[cfg(not(target_family = "wasm"))]
pub use ferroui_base::platform::{IManagedDispatcherInputProvider, ManagedDispatcherImpl};
pub use ferroui_base::rendering::{
    DefaultRenderLoop, DefaultRenderTimer, DefaultRenderTimerImpl, FramePacer, IRenderLoop, IRenderLoopTask,
    IRenderTimer, InputRateTracker, RenderLoop, RenderTimerSubscription, RenderTimerTick, UiThreadRenderTimer,
    HIGH_INPUT_RATE_HZ, INPUT_RATE_WINDOW, INTERVAL_120_HZ, INTERVAL_30_HZ, INTERVAL_60_HZ, PROMOTION_KEEP_ALIVE,
};
#[cfg(not(target_family = "wasm"))]
pub use ferroui_base::rendering::{SleepLoopRenderTimer, ThreadProxyRenderTimer};
pub use ferroui_base::threading::{
    self, Dispatcher, DispatcherPriority, DispatcherTimer, IDispatcher, IDispatcherImpl, IDispatcherSignal,
};
pub use raw_window_handle;
