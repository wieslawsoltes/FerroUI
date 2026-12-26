//! Platform windowing, screen, tray, dialog, input pane, insets, settings,
//! cursor, icon, native control host, and OS integration contracts.

pub mod jump_list;
pub mod notifications;

mod activatable_lifetime;
mod default_platform_settings;
mod i_autofill_impl;
mod i_credential_impl;
mod i_cursor_factory;
mod i_cursor_impl;
mod i_input_pane;
mod i_insets_manager;
mod i_mac_os_top_level_platform_handle;
mod i_native_application_commands;
mod i_native_control_host_impl;
mod i_platform_behavior_inhibition;
mod i_platform_dialog_impl;
mod i_platform_feedback;
mod i_platform_icon_loader;
mod i_platform_lifetime_events_impl;
mod i_platform_menu_impl;
mod i_platform_picker_impl;
mod i_platform_settings;
mod i_popup_impl;
mod i_screen_impl;
mod i_share_impl;
mod i_spell_checker;
mod i_text_menu_impl;
mod i_top_level_impl;
mod i_tray_icon_impl;
mod i_wayland_options_toplevel_impl_feature;
mod i_win32_options_top_level_impl;
mod i_window_base_impl;
mod i_window_icon_impl;
mod i_window_impl;
mod i_windowing_platform;
mod i_x11_options_toplevel_impl_feature;
mod platform_allowed_window_actions;
mod platform_color_values;
mod platform_manager;
mod platform_requested_drawn_decoration;
mod screen;
mod screen_helper;
mod system_navigation;
mod win32_types;
mod window_types;

pub use activatable_lifetime::{
    ActivatableLifetimeBase, ActivatedEventArgs, ActivationKind, FileActivatedEventArgs, IActivatableLifetime,
    ProtocolActivatedEventArgs,
};
pub use crate::menu::{INativeMenuExporter, ITopLevelNativeMenuExporter};
pub use crate::storage::{
    IMountedVolumeInfoProvider, IStorageProviderFactory, ManagedSystemDialogsPreference, MountedVolumeInfo,
    MANAGED_STORAGE_FALLBACK_KEY,
};
pub use default_platform_settings::DefaultPlatformSettings;
pub use ferroui_graphics_contracts::platform::INativePlatformHandleSurface;
pub use ferroui_platform_core::{
    INativeControlHostDestroyableControlHandle, IOptionalFeatureProvider, IPlatformHandle, PlatformHandle,
    PlatformRawHandle,
};
pub use i_autofill_impl::{AutofillField, AutofillFieldId, AutofillSession, AutofillSessionId, IAutofillImpl};
pub use i_credential_impl::{
    CredentialError, ICredentialImpl, PasskeyAssertion, PasskeyCreationOptions, PasskeyRegistration,
    PasskeyRequestOptions,
};
pub use i_cursor_factory::ICursorFactory;
pub use i_cursor_impl::ICursorImpl;
pub use i_input_pane::{
    is_input_pane_padding_requested, register_input_pane_padding_hook, request_input_pane_padding, IInputPane,
    InputPaneBase, InputPaneState, InputPaneStateEventArgs,
};
pub use i_insets_manager::{
    is_insets_padding_requested, register_insets_padding_hook, request_insets_padding, IInsetsManager,
    InsetsManagerBase, SafeAreaChangedArgs, SystemBarTheme,
};
pub use i_mac_os_top_level_platform_handle::IMacOSTopLevelPlatformHandle;
pub use i_native_application_commands::INativeApplicationCommands;
pub use i_native_control_host_impl::{INativeControlHostControlTopLevelAttachment, INativeControlHostImpl};
pub use i_platform_behavior_inhibition::IPlatformBehaviorInhibition;
pub use i_platform_dialog_impl::{
    IPlatformDialogImpl, PlatformActionSheetItem, PlatformActionSheetRequest, PlatformAlertRequest,
    PlatformDialogCompletion, PlatformDialogOperation,
};
pub use i_platform_feedback::{FeedbackAction, FeedbackType, IPlatformFeedback};
pub use i_platform_icon_loader::IPlatformIconLoader;
pub use i_platform_lifetime_events_impl::IPlatformLifetimeEventsImpl;
pub use i_platform_menu_impl::{
    IPlatformMenuIcon, IPlatformMenuImpl, PlatformMenuEntry, PlatformMenuImage, PlatformMenuItem, PlatformMenuKind,
    PlatformMenuRequest, PlatformMenuToggleType,
};
pub use i_platform_picker_impl::{
    ColorPickRequest, DatePickRequest, FontPickRequest, IPlatformPickerImpl, ItemPickRequest, PickedFont,
    PlatformPickerItem, PlatformPickerKind, TimePickRequest,
};
pub use i_platform_settings::{
    scaled_font_size, IPlatformAccessibilitySettings, IPlatformSettings, PlatformAccessibilityValues, ThermalState,
};
pub use i_popup_impl::IPopupImpl;
pub use i_screen_impl::{IScreenImpl, PlatformScreen, ScreensBase, ScreensBaseImpl, ScreensBaseImplExt};
pub use i_share_impl::{IShareImpl, ShareError, ShareRequest, ShareResult, ShareUIOptions, ShareUITheme};
pub use i_spell_checker::{
    register_spell_checker, spell_checker, ISpellChecker, SpellCheckCompletion, SpellingError,
};
pub use i_text_menu_impl::{
    ITextMagnifierImpl, ITextMenuImpl, TextMenuCommand, TextMenuCommands, TextMenuKind, TextMenuRequest,
};
pub use i_top_level_impl::ITopLevelImpl;
pub use i_tray_icon_impl::{ITrayIconImpl, ITrayIconWithIsTemplateImpl};
pub use i_wayland_options_toplevel_impl_feature::IWaylandOptionsToplevelImplFeature;
pub use i_win32_options_top_level_impl::{IWin32OptionsTopLevelImpl, NonClientHitTestCallback};
pub use i_window_base_impl::IWindowBaseImpl;
pub use i_window_icon_impl::IWindowIconImpl;
pub use i_window_impl::IWindowImpl;
pub use i_windowing_platform::IWindowingPlatform;
pub use i_x11_options_toplevel_impl_feature::{IX11OptionsToplevelImplFeature, X11NetWmWindowType};
pub use platform_allowed_window_actions::PlatformAllowedWindowActions;
pub use platform_color_values::{
    AccentColorShades, ColorContrastPreference, PlatformColorValues, PlatformContrast, PlatformThemeVariant,
    SystemColors,
};
pub use platform_manager::PlatformManager;
pub use platform_requested_drawn_decoration::PlatformRequestedDrawnDecoration;
pub use raw_window_handle;
pub use screen::{Screen, ScreenOrientation};
pub use screen_helper::ScreenHelper;
pub use system_navigation::{
    BackGestureEdge, BackGestureTransition, ISystemNavigationManagerImpl, PlatformBackGestureEvent,
    PlatformBackGestureHandler, PlatformBackRequestedEvent,
};
pub use win32_types::{
    CustomWindowStylesCallback, CustomWndProcHookCallback, Win32HitTestValue, WindowCornerPreference,
};
pub use window_types::{
    AcrylicPlatformCompensationLevels, ContentDialogButton, ContentDialogResult, ShutdownRequestedEventArgs,
    WindowCloseReason, WindowClosingEventArgs, WindowDecorations, WindowEdge, WindowResizeReason,
    WindowResizedEventArgs, WindowStartupLocation, WindowState, WindowTransparencyLevel,
    WindowTransparencyLevelCollection,
};
