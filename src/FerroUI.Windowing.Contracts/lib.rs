//! Cross-platform OS windowing, raw input, clipboard, drag-and-drop, IME,
//! storage, native menu, popup, screen, tray, and native host contracts.
//!
//! Zero dependencies on `ferroui-base`, `ferroui-controls`, or `ferroui-dialogs`.
//! Bridges [`ferroui_platform_core`], [`ferroui_graphics_contracts`],
//! [`ferroui_rendering_contracts`], [`ferroui_accessibility_contracts`], and
//! `raw-window-handle` 0.6.

pub use ferroui_accessibility_contracts as accessibility;
pub use ferroui_geometry as geometry;
pub use ferroui_graphics_contracts as graphics;
pub use ferroui_platform_core as core;
pub use ferroui_rendering_contracts as rendering;
pub use raw_window_handle;

pub mod easing;
pub mod input;
mod markup_shims;
pub mod menu;
pub mod platform;
pub mod popup_positioning;
pub mod storage;
mod styled_value_impls;
pub mod system_backdrops;

pub use easing::{IEasing, SharedEasing};
pub use menu::{
    remove_access_key_marker, INativeMenuExporter, INativeMenuItemModel, INativeMenuModel, ITopLevelNativeMenuExporter,
    MenuItemToggleType, NativeMenuItemModel, NativeMenuItemToggleType, NativeMenuModel,
};
pub use platform::{
    AcrylicPlatformCompensationLevels, ActivatableLifetimeBase, ActivatedEventArgs, ActivationKind,
    ContentDialogButton, ContentDialogResult, CustomWindowStylesCallback, CustomWndProcHookCallback,
    DefaultPlatformSettings, FeedbackAction, FeedbackType, FileActivatedEventArgs, IActivatableLifetime,
    IAutofillImpl, ICredentialImpl, ICursorFactory, ICursorImpl, IInputPane, IInsetsManager,
    IMacOSTopLevelPlatformHandle, IMountedVolumeInfoProvider, INativeApplicationCommands,
    INativeControlHostControlTopLevelAttachment, INativeControlHostDestroyableControlHandle, INativeControlHostImpl,
    INativePlatformHandleSurface, IOptionalFeatureProvider, IPlatformAccessibilitySettings,
    IPlatformBehaviorInhibition, IPlatformDialogImpl, IPlatformFeedback, IPlatformHandle, IPlatformIconLoader,
    IPlatformLifetimeEventsImpl, IPlatformMenuImpl, IPlatformPickerImpl, IPlatformSettings, IPopupImpl, IScreenImpl,
    IShareImpl, ISpellChecker, IStorageProviderFactory, ISystemNavigationManagerImpl, ITextMagnifierImpl,
    ITextMenuImpl, ITopLevelImpl, ITrayIconImpl, ITrayIconWithIsTemplateImpl, IWaylandOptionsToplevelImplFeature,
    IWin32OptionsTopLevelImpl, IWindowBaseImpl, IWindowIconImpl, IWindowImpl, IWindowingPlatform,
    IX11OptionsToplevelImplFeature, InputPaneBase, InputPaneState, InputPaneStateEventArgs, InsetsManagerBase,
    ManagedSystemDialogsPreference, MountedVolumeInfo, PlatformAllowedWindowActions, PlatformColorValues,
    PlatformContrast, PlatformHandle, PlatformManager, PlatformRawHandle, PlatformRequestedDrawnDecoration,
    PlatformScreen, PlatformThemeVariant, ProtocolActivatedEventArgs, SafeAreaChangedArgs, Screen, ScreenHelper,
    ScreenOrientation, ShutdownRequestedEventArgs, SystemBarTheme, ThermalState, Win32HitTestValue,
    WindowCloseReason, WindowClosingEventArgs, WindowCornerPreference, WindowDecorations, WindowEdge,
    WindowResizeReason, WindowResizedEventArgs, WindowStartupLocation, WindowState, WindowTransparencyLevel,
    WindowTransparencyLevelCollection, X11NetWmWindowType, MANAGED_STORAGE_FALLBACK_KEY,
};
pub use popup_positioning::{
    IManagedPopupPositionerPopup, IPopupPositioner, ManagedPopupPositioner, ManagedPopupPositionerPopupImplHelper,
    ManagedPopupPositionerScreenInfo, MoveResizeDelegate, PopupAnchor, PopupGravity,
    PopupPositionerConstraintAdjustment, PopupPositionerParameters,
};
pub use system_backdrops::{
    DesktopAcrylicKind, MicaKind, PlatformSystemBackdrop, PlatformSystemBackdropKind, SystemBackdropState,
    SystemBackdropSupport, SystemBackdropTheme,
};
