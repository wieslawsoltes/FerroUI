//! Cross-platform OS windowing, popup, screen, tray, and native host contracts.
//!
//! Bridges [`ferroui_platform_core`], [`ferroui_graphics_contracts`],
//! [`ferroui_accessibility_contracts`], and `raw-window-handle` 0.6.

pub use ferroui_accessibility_contracts as accessibility;
pub use ferroui_graphics_contracts as graphics;
pub use ferroui_platform_core as core;
pub use raw_window_handle;

pub use ferroui_controls::platform::{
    IInputPane, IInsetsManager, IMenuInteractionHandler, INativeApplicationCommands,
    INativeControlHostControlTopLevelAttachment, INativeControlHostDestroyableControlHandle, INativeControlHostImpl,
    INativeMenuExporter, INativeMenuExporterProvider, INativePlatformHandleSurface, IPlatformDialogImpl,
    IPlatformFeedback, IPlatformHandle, IPlatformIconLoader, IPlatformLifetimeEventsImpl, IPopupImpl, IScreenImpl,
    ITopLevelImpl, ITopLevelNativeMenuExporter, ITrayIconImpl, ITrayIconWithIsTemplateImpl,
    IWaylandOptionsToplevelImplFeature, IWin32OptionsTopLevelImpl, IWindowBaseImpl, IWindowIconImpl, IWindowImpl,
    IWindowingPlatform, IX11OptionsToplevelImplFeature, PlatformAllowedWindowActions, PlatformHandle, PlatformManager,
    PlatformRawHandle, PlatformRequestedDrawnDecoration, PlatformScreen, Screen, ScreenHelper, ScreenOrientation,
};
