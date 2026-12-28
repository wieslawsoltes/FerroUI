//! Standalone FerroUI platform-core primitives and contracts.
//!
//! Zero `ferroui-base` / `ferroui-controls` dependencies. Owns geometry re-exports,
//! native `!Send` task executors, [`Dispatcher`], [`RenderLoop`], [`FramePacer`],
//! [`Logger`], unified `raw-window-handle` 0.6 platform handles ([`IPlatformHandle`],
//! [`PlatformHandle`], [`PlatformRawHandle`]), [`IRuntimePlatform`], dynamic library
//! loading, core telemetry, and pure value utilities.

pub use ferroui_geometry as geometry;
pub use ferroui_geometry::{
    CornerRadius, LtrbPixelRect, LtrbRect, Matrix, MatrixDecomposed, PixelPoint, PixelRect, PixelSize, PixelVector,
    Point, Rect, RelativePoint, RelativeRect, RelativeScalar, RelativeUnit, RenderTargetCorruptedError,
    RenderTargetNotReadyError, RoundedRect, Size, SurfaceOrientation, Thickness, Vector, Vector3D,
};

pub use ferroui_system::ferro_thread_local;
pub use ferroui_system::task::{
    self, snapshot_channel, AbortHandle, BackgroundExecutor, Canceled, FirstPoll, ForegroundExecutor, JoinError,
    JoinHandle, Runnable, Schedule, Shared, SnapshotReceiver, SnapshotRecvFuture, SnapshotSendFuture, SnapshotSender,
    Task, TryRecvError, TrySendError,
};
pub mod disposable;
pub use disposable::*;
pub use ferroui_system::{IDisposable, Subscription};

pub mod animation;
mod any_value;
pub mod diagnostics;
#[doc(hidden)]
pub mod ferro_locator;
pub mod logging;
mod markup_shims;
pub mod platform;
#[doc(hidden)]
pub mod refusal;
pub mod rendering;
pub mod threading;
#[doc(hidden)]
pub mod type_names;
pub mod utilities;

pub use animation::{BounceEaseUtils, EasingUtils, KeySplineSolver, PlaybackDirection};
pub use any_value::{value_equals, AnyValue, BoxedValue, PropertyValue};
#[cfg(any(test, feature = "testing"))]
#[doc(hidden)]
pub use any_value::{Parts, PLACES_ASKED};
pub use ferro_locator::{
    FerroLocator, FrequentService, IFerroDependencyResolver, LocatorExtensions, RegistrationHelper, ServiceHandle,
};
pub use logging::{register_log_source_type_name, ILogSink, LogArea, LogEventLevel, Logger, ParametrizedLogger, StringLogSink};
pub use platform::{
    application_name, default_raw_display_handle, default_raw_window_handle, is_design_mode,
    register_application_name_provider, set_application_name, set_is_design_mode, FormFactorType,
    INativeControlHostDestroyableControlHandle, IOptionalFeatureProvider, IPlatformHandle,
    IPlatformThreadingInterface, IRuntimePlatform, IScopedResource, PlatformHandle, PlatformRawHandle,
    PlatformTimerHandle, RuntimePlatformInfo, ScopedResource, StandardRuntimePlatform, ThermalState, UnmanagedBlob,
};
#[cfg(not(target_family = "wasm"))]
pub use platform::{IManagedDispatcherInputProvider, ManagedDispatcherImpl};
pub use raw_window_handle;
pub use rendering::{
    DefaultRenderLoop, DefaultRenderTimer, DefaultRenderTimerImpl, FramePacer, IRenderLoop, IRenderLoopTask, SharedCompositorClock,
    IRenderTimer, InputRateTracker, OwnedDisposable, OwnedDisposableValue, RenderLoop, RenderTimerSubscription,
    RenderTimerTick, UiThreadRenderTimer, HIGH_INPUT_RATE_HZ, INPUT_RATE_WINDOW, INTERVAL_120_HZ, INTERVAL_30_HZ,
    INTERVAL_60_HZ, PROMOTION_KEEP_ALIVE,
};
#[cfg(not(target_family = "wasm"))]
pub use rendering::{SleepLoopRenderTimer, ThreadProxyRenderTimer};
pub use threading::{
    Dispatcher, DispatcherFrame, DispatcherOperation, DispatcherOperationStatus, DispatcherPriority, DispatcherTimer,
    IControlledDispatcherImpl, IDispatcher, IDispatcherImpl, IDispatcherImplWithExplicitBackgroundProcessing,
    IDispatcherImplWithPendingInput, IDispatcherSignal,
};

#[cfg(feature = "language-binding")]
#[doc(hidden)]
pub use ferro_locator::set_stand_ins;

mod styled_value_impls {
    use crate::animation::PlaybackDirection;
    use crate::platform::FormFactorType;
    use crate::utilities::{
        CalendarWeekRule, CultureInfo, DateTime, DateTimeKind, DateTimeOffset, DayOfWeek, Decimal, NumberStyles,
        SignedDuration, Uri, UriKind, UriRef,
    };

    // SAFETY: a clone copies plain numbers and two are compared by their numbers.
    ferroui_system::styled_value!(unsafe stated_with_comparison SignedDuration);
    ferroui_system::styled_value!(shared CultureInfo, DateTime, DateTimeOffset, Decimal, Uri, UriRef);
    ferroui_system::styled_value!(flags NumberStyles);
    ferroui_system::__styled_enum!(DateTimeKind { Unspecified, Utc, Local });
    ferroui_system::__styled_enum!(DayOfWeek {
        Sunday,
        Monday,
        Tuesday,
        Wednesday,
        Thursday,
        Friday,
        Saturday,
    });
    ferroui_system::__styled_enum!(CalendarWeekRule { FirstDay, FirstFullWeek, FirstFourDayWeek });
    ferroui_system::__styled_enum!(UriKind { RelativeOrAbsolute, Absolute, Relative });
    ferroui_system::__styled_enum!(FormFactorType { Unknown, Desktop, Mobile, TV });
    ferroui_system::__styled_enum!(PlaybackDirection { Normal, Reverse, Alternate, AlternateReverse });
}
