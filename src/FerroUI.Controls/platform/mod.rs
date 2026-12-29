//! The windowing platform contracts: what an OS backend implements to give
//! the toolkit windows, popups, screens, tray icons and related services.

pub(crate) mod default_menu_interaction_handler;
mod dialogs;
mod i_menu_interaction_handler;
mod i_top_level_native_menu_exporter;
mod in_process_drag_source;
mod mac_os_properties;
mod platform_feedback;
mod platform_manager;
mod wayland_properties;
mod win32_properties;
mod x11_properties;

pub use default_menu_interaction_handler::{
    DefaultMenuInteractionHandler, DefaultMenuInteractionHandlerOverrides, MenuDelayRun,
};
pub use dialogs::{
    managed_storage_fallback, IMountedVolumeInfoProvider, IStorageProviderFactory, ManagedStorageFallbackFactory,
    ManagedSystemDialogsPreference, MountedVolumeInfo, MANAGED_STORAGE_FALLBACK_KEY,
};
pub use ferroui_base::platform::{
    raw_window_handle, ColorContrastPreference, INativePlatformHandleSurface, IPlatformHandle, IPlatformIconLoader,
    IWindowIconImpl, PlatformHandle, PlatformRawHandle, PlatformThemeVariant,
};
pub use ferroui_windowing_contracts::platform::{
    FeedbackAction, FeedbackType, IInputPane, IInsetsManager, INativeApplicationCommands,
    INativeControlHostControlTopLevelAttachment, INativeControlHostDestroyableControlHandle, INativeControlHostImpl,
    IPlatformDialogImpl, IPlatformFeedback, IPlatformLifetimeEventsImpl, IPopupImpl, IScreenImpl, ITopLevelImpl,
    ITrayIconImpl, ITrayIconWithIsTemplateImpl, IWaylandOptionsToplevelImplFeature, IWin32OptionsTopLevelImpl,
    IWindowBaseImpl, IWindowImpl, IWindowingPlatform, IX11OptionsToplevelImplFeature, InputPaneBase, InputPaneState,
    InputPaneStateEventArgs, InsetsManagerBase, PlatformActionSheetItem, PlatformActionSheetRequest,
    PlatformAlertRequest, PlatformAllowedWindowActions, PlatformDialogCompletion, PlatformDialogOperation,
    PlatformRequestedDrawnDecoration, PlatformScreen, SafeAreaChangedArgs, Screen, ScreenHelper, ScreenOrientation,
    ScreensBase, ScreensBaseImpl, ScreensBaseImplExt, SystemBarTheme, X11NetWmWindowType,
};
pub use i_menu_interaction_handler::IMenuInteractionHandler;
pub use i_top_level_native_menu_exporter::{
    as_native_menu_exporter_provider, register_native_menu_exporter_provider, INativeMenuExporter,
    INativeMenuItemModel, INativeMenuModel, INativeMenuExporterProvider, ITopLevelNativeMenuExporter,
};
pub use in_process_drag_source::InProcessDragSource;
pub use mac_os_properties::MacOSProperties;
pub use platform_feedback::{PlatformFeedback, PlatformFeedbackExtensions};
pub(crate) use platform_feedback::platform_feedback_of;
pub use platform_manager::{platform_manager_can_make, PlatformManager};
pub use wayland_properties::WaylandProperties;
pub use win32_properties::{
    CustomWindowStylesCallback, CustomWndProcHookCallback, Win32HitTestValue, Win32Properties, WindowCornerPreference,
};
pub use x11_properties::X11Properties;

#[cfg(test)]
mod default_menu_interaction_handler_tests;
#[cfg(test)]
mod i_screen_impl_tests;
#[cfg(test)]
mod input_pane_tests;
#[cfg(test)]
mod platform_manager_tests;
#[cfg(test)]
mod wayland_properties_tests;
