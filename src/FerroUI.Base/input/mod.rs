//! The input system: input elements, routed input events, input devices
//! and focus.

pub mod gesture_recognizers;
pub mod navigation;
pub use ferroui_windowing_contracts::input::platform;
pub mod raw;
pub mod text_input;

mod access_key_handler;
mod context_requested_event_args;
mod drag_drop;
mod drag_drop_device;
mod drag_event_args;
mod find_next_element_options;
mod focus_changed_event_args;
mod focus_changing_event_args;
mod focus_helpers;
mod focus_manager;
mod gestures;
mod holding_routed_event_args;
mod i_access_key_handler;
mod i_clickable_control;
mod i_closeable;
mod i_command;
mod i_command_source;
mod i_custom_keyboard_navigation;
mod i_focus_manager;
mod i_focus_scope;
mod i_input_device;
mod i_input_element;
mod i_input_manager;
mod i_input_root;
mod i_key_modifiers_event_args;
mod i_keyboard_device;
mod i_keyboard_navigation_handler;
mod i_main_menu;
mod i_mouse_device;
mod i_navigable_container;
mod i_pen_device;
mod i_pointer;
mod i_pointer_device;
mod i_scrollable;
mod input_element;
mod input_element_effects;
mod input_element_gestures;
pub(crate) mod input_extensions;
mod input_manager;
mod input_method;
mod input_scope;
mod key_binding;
mod key_event_args;
mod keyboard_device;
mod keyboard_navigation;
mod keyboard_navigation_handler;
mod keyboard_navigation_mode;
mod mouse_device;
mod navigation_method;
mod pen_device;
mod pinch_event_args;
mod pointer;
mod pointer_delta_event_args;
mod pointer_event_args;
mod pointer_over_pre_processor;
mod pointer_point;
mod pointer_wheel_event_args;
mod pull_gesture_event_args;
mod scroll_gesture_event_args;
mod scroll_physics;
mod swipe_direction;
mod swipe_gesture_event_args;
mod tapped_event_args;
mod text_input_event_args;
mod touch_device;
mod vector_event_args;

pub use access_key_handler::{AccessKeyEventArgs, AccessKeyHandler, AccessKeyPressedEventArgs, AccessKeyRegistration};
pub use context_requested_event_args::ContextRequestedEventArgs;
pub use drag_drop::DragDrop;
pub use drag_drop_device::DragDropDevice;
pub use drag_event_args::DragEventArgs;
pub use ferroui_windowing_contracts::input::{
    AsyncDataTransferExtensions, AsyncDataTransferItemExtensions, AsyncDataTransferItems, Cursor, DataFormat,
    DataFormatKind, DataFormatOf, DataPackage, DataPackageOperation, DataPackagePropertySet, DataTransfer,
    DataTransferExtensions, DataTransferItem, DataTransferItemExtensions, DataTransferItems, DragDropEffects,
    IAsyncDataTransfer, IAsyncDataTransferItem, IDataTransfer, IDataTransferItem, IKeyEventData, InputDeviceId,
    InputDeviceKind, InputScopeNameValue, IntermediatePoints, Key, KeyDeviceType, KeyGesture, KeyModifiers, KeyStates,
    KeySymbolHelper, KnownPlatformKeyInfoFormats, LocalBoxFuture, MouseButton, NavigationDirection, ParseCursorError,
    ParseKeyError, ParseKeyModifiersError, ParsePhysicalKeyError, PhysicalKey, PlatformKeyInfo, PlatformRawDragEvent,
    PlatformRawGestureEvent, PlatformRawInputEvent, PlatformRawInputEventKind, PlatformRawKeyEvent,
    PlatformRawPointerEvent, PlatformRawTextEvent, PlatformRawTouchEvent, PlatformRawWheelEvent, PlatformWheelDelta,
    PointerPointProperties, PointerType, PointerUpdateKind, PointerWheelGesture, PointerWheelPhase, RawInputModifiers,
    StandardCursorType, WindowDecorationsElementRole, WindowDragTrigger, WindowId,
};
pub use find_next_element_options::FindNextElementOptions;
pub use focus_changed_event_args::FocusChangedEventArgs;
pub use focus_changing_event_args::FocusChangingEventArgs;
pub(crate) use focus_helpers::FocusHelpers;
pub use focus_manager::FocusManager;
pub use gestures::Gestures;
pub use holding_routed_event_args::{HoldingRoutedEventArgs, HoldingState};
pub use i_access_key_handler::IAccessKeyHandler;
pub use i_clickable_control::IClickableControl;
pub use i_closeable::ICloseable;
pub use i_command::ICommand;
pub use i_command_source::ICommandSource;
pub use i_custom_keyboard_navigation::ICustomKeyboardNavigation;
pub use i_focus_manager::IFocusManager;
pub use i_focus_scope::IFocusScope;
pub use i_input_device::IInputDevice;
pub use i_input_element::IInputElement;
pub use i_input_manager::IInputManager;
pub use i_input_root::IInputRoot;
pub use i_key_modifiers_event_args::IKeyModifiersEventArgs;
pub use i_keyboard_device::IKeyboardDevice;
pub use i_keyboard_navigation_handler::IKeyboardNavigationHandler;
pub use i_main_menu::IMainMenu;
pub use i_mouse_device::IMouseDevice;
pub use i_navigable_container::INavigableContainer;
pub use i_pen_device::IPenDevice;
pub use i_pointer::IPointer;
pub use i_pointer_device::IPointerDevice;
pub use i_scrollable::IScrollable;
pub use input_element::{InputElement, InputElementImpl, InputElementImplExt, InputElementVTable};
pub use input_manager::InputManager;
pub use input_method::InputMethod;
pub use input_scope::{InputScope, InputScopeName, IntoInputScope};
pub use key_binding::KeyBinding;
pub use key_event_args::KeyEventArgs;
pub use keyboard_device::KeyboardDevice;
pub use keyboard_navigation::KeyboardNavigation;
pub use keyboard_navigation_handler::KeyboardNavigationHandler;
pub use keyboard_navigation_mode::KeyboardNavigationMode;
pub use mouse_device::MouseDevice;
pub use navigation::{XYFocus, XYFocusNavigationModes, XYFocusNavigationStrategy};
pub use navigation_method::NavigationMethod;
pub use pen_device::PenDevice;
pub use pinch_event_args::{PinchEndedEventArgs, PinchEventArgs};
pub use pointer::{CaptureSource, Pointer};
pub use pointer_delta_event_args::PointerDeltaEventArgs;
pub use pointer_event_args::{
    PointerCaptureChangingEventArgs, PointerCaptureLostEventArgs, PointerEventArgs, PointerPressedEventArgs,
    PointerReleasedEventArgs,
};
pub use pointer_over_pre_processor::PointerOverPreProcessor;
pub use pointer_point::PointerPoint;
pub use pointer_wheel_event_args::PointerWheelEventArgs;
pub use pull_gesture_event_args::{PullDirection, PullGestureEndedEventArgs, PullGestureEventArgs};
pub use scroll_gesture_event_args::{
    ScrollGestureEndedEventArgs, ScrollGestureEventArgs, ScrollGestureInertiaStartingEventArgs,
};
pub use scroll_physics::{
    rubber_band_distance, rubber_band_pull, AndroidScrollPhysics, AppleScrollPhysics, OverscrollEffect,
    OverscrollMotion, PlatformScrolling, ScrollPhysics, ScrollPhysicsKind, StandardScrollPhysics,
};
pub use swipe_direction::SwipeDirection;
pub use swipe_gesture_event_args::{SwipeGestureEndedEventArgs, SwipeGestureEventArgs};
pub use tapped_event_args::TappedEventArgs;
pub use text_input_event_args::TextInputEventArgs;
pub use touch_device::TouchDevice;
pub use vector_event_args::VectorEventArgs;

crate::ferro_markup_enum!(
    InputScopeNameValue {
        Default: 0, Url: 1, EmailSmtpAddress: 5, PersonalFullName: 7, CurrencyAmountAndSymbol: 20, CurrencyAmount: 21,
        DateMonthNumber: 23, DateDayNumber: 24, DateYear: 25, Digits: 28, Number: 29, Password: 31,
        TelephoneNumber: 32, TelephoneCountryCode: 33, TelephoneAreaCode: 34, TelephoneLocalNumber: 35, TimeHour: 37,
        TimeMinutesOrSeconds: 38, NumberFullWidth: 39, AlphanumericHalfWidth: 40, AlphanumericFullWidth: 41,
        Hiragana: 44, KatakanaHalfWidth: 45, KatakanaFullWidth: 46, Hanja: 47, HangulHalfWidth: 48, HangulFullWidth: 49,
        Search: 50, Formula: 51, SearchIncremental: 52, ChineseHalfWidth: 53, ChineseFullWidth: 54, NativeScript: 55,
        Text: 57, Chat: 58, NameOrPhoneNumber: 59, EmailNameOrAddress: 60, Maps: 62, NumericPassword: 63, NumericPin: 64,
        AlphanumericPin: 65, FormulaNumber: 67, ChatWithoutEmoji: 68,
    },
    { external_styled: true, namespace: "FerroUI.Input" }
);

#[cfg(test)]
mod data_package_tests;
#[cfg(test)]
mod data_transfer_tests;
#[cfg(test)]
mod input_tests;
#[cfg(test)]
mod input_scope_tests;
#[cfg(test)]
mod pointer_capture_tests;
