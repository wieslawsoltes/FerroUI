//! Pure input value types, raw platform input events, data transfer,
//! clipboard, drag-and-drop, and IME contracts.

pub mod platform;
pub mod raw;
pub mod text_input;

mod async_data_transfer_extensions;
mod async_data_transfer_item_extensions;
mod async_to_sync_data_transfer;
mod async_to_sync_data_transfer_item;
mod cursor;
mod data_format;
mod data_format_kind;
mod data_format_of_t;
mod data_package;
mod data_package_operation;
mod data_transfer;
mod data_transfer_extensions;
mod data_transfer_item;
mod data_transfer_item_extensions;
mod drag_drop_effects;
mod i_async_data_transfer;
mod i_async_data_transfer_item;
mod i_data_transfer;
mod i_data_transfer_item;
mod input_scope_name_value;
mod key;
mod key_device_type;
mod key_gesture;
mod key_modifiers;
mod key_symbol_helper;
mod navigation_direction;
mod physical_key;
mod physical_key_extensions;
mod platform_key_info;
mod platform_wheel_delta;
mod pointer_types;
mod pointer_wheel_gesture;
mod sync_to_async_data_transfer;
mod sync_to_async_data_transfer_item;
mod window_decorations_element_role;

pub use async_data_transfer_extensions::{AsyncDataTransferExtensions, AsyncDataTransferItems};
pub use async_data_transfer_item_extensions::AsyncDataTransferItemExtensions;
pub use cursor::{Cursor, ParseCursorError, StandardCursorType};
pub use data_format::DataFormat;
pub use data_format_kind::DataFormatKind;
pub use data_format_of_t::DataFormatOf;
pub use data_package::{DataPackage, DataPackagePropertySet};
pub use data_package_operation::DataPackageOperation;
pub use data_transfer::DataTransfer;
pub use data_transfer_extensions::{DataTransferExtensions, DataTransferItems};
pub use data_transfer_item::DataTransferItem;
pub use data_transfer_item_extensions::DataTransferItemExtensions;
pub use drag_drop_effects::DragDropEffects;
pub use i_async_data_transfer::IAsyncDataTransfer;
pub use i_async_data_transfer_item::{IAsyncDataTransferItem, LocalBoxFuture};
pub use i_data_transfer::IDataTransfer;
pub use i_data_transfer_item::IDataTransferItem;
pub use input_scope_name_value::InputScopeNameValue;
pub use key::{Key, ParseKeyError};
pub use key_device_type::KeyDeviceType;
pub use key_gesture::{IKeyEventData, KeyGesture};
pub use key_modifiers::{KeyModifiers, KeyStates, ParseKeyModifiersError, RawInputModifiers};
pub use key_symbol_helper::KeySymbolHelper;
pub use navigation_direction::NavigationDirection;
pub use physical_key::{ParsePhysicalKeyError, PhysicalKey};
pub use platform_key_info::{KnownPlatformKeyInfoFormats, PlatformKeyInfo};
pub use platform_wheel_delta::PlatformWheelDelta;
pub use pointer_types::{IntermediatePoints, MouseButton, PointerPointProperties, PointerType, PointerUpdateKind};
pub use pointer_wheel_gesture::{next_scroll_gesture_id, PointerWheelGesture, PointerWheelPhase};
pub use raw::{
    InputDeviceId, InputDeviceKind, PlatformRawDragEvent, PlatformRawGestureEvent, PlatformRawInputEvent,
    PlatformRawInputEventKind, PlatformRawKeyEvent, PlatformRawPointerEvent, PlatformRawTextEvent,
    PlatformRawTouchEvent, PlatformRawWheelEvent, RawDragEventType, RawKeyEventType, RawPointerEventType,
    RawPointerPoint, RawSizeEventArgs, WindowDragTrigger, WindowId,
};
pub use window_decorations_element_role::WindowDecorationsElementRole;
