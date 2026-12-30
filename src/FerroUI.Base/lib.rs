//! FerroUI base library: the object model, property system, layout, input,
//! media and rendering contracts shared by every other FerroUI crate.

// The macros that make an object where it stays name this crate, here as elsewhere.
extern crate self as ferroui_base;

#[doc(hidden)]
pub use ferroui_ident_macros::ferro_idents as __paste;

pub mod animation;
pub mod collections;
pub mod controls;
pub mod data;
pub mod diagnostics;
/// Thread-local variables for every target (`ferroui_system::ferro_thread_local`): the module and
/// the macro, at the paths they had when they were defined here.
pub use ferroui_system::ferro_thread_local;
/// An allocator that gives what the thread of the user interface frees to what it makes next.
pub use ferroui_system::memory;
/// The cell of code that is copied often, and the options of such code (`ferroui_system::cell`).
pub use ferroui_system::{cell, expected};
#[doc(hidden)]
pub use ferroui_system::__ferro_thread_local_table;
pub mod input;
pub mod interactivity;
pub mod layout;
pub use ferroui_platform_core::logging;
pub mod logical_tree;
pub mod media;
pub mod metadata;
pub use ferroui_rendering_contracts::numerics;
pub mod platform;
pub mod reactive;
pub mod rendering;
mod stored_call;
pub mod styling;
pub use ferroui_platform_core::threading;
pub mod utilities;
pub mod visual_tree;

#[doc(hidden)]
pub mod property_store;

#[doc(hidden)]
pub use ferroui_platform_core::refusal;

#[doc(hidden)]
pub use ferroui_platform_core::{count_activity, perf_count, perf_count_virtual, refuse, start_time, unless_refused};
#[doc(hidden)]
pub use ferroui_graphics_contracts::pixels_stay;
#[cfg(all(unix, not(target_os = "emscripten")))]
#[doc(hidden)]
pub use ferroui_platform_core::native_functions;

#[doc(hidden)]
pub mod type_names;

#[doc(hidden)]
pub mod contract_types {
    pub use ferroui_accessibility_contracts::{
        AccessibilityView, AutomationControlType, AutomationLandmarkType, AutomationLiveSetting,
        ExpandCollapseState, IsOffscreenBehavior, TextEditChangeType,
    };
    pub use ferroui_windowing_contracts::menu::MenuItemToggleType;
    pub use ferroui_windowing_contracts::platform::{
        AcrylicPlatformCompensationLevels, ContentDialogButton, FeedbackType, Win32HitTestValue,
        WindowCloseReason, WindowCornerPreference, WindowDecorations, WindowEdge,
        WindowResizeReason, WindowStartupLocation, WindowState, WindowTransparencyLevel,
        WindowTransparencyLevelCollection, X11NetWmWindowType,
    };
    pub use ferroui_windowing_contracts::popup_positioning::{
        PopupAnchor, PopupGravity, PopupPositionerConstraintAdjustment,
    };
}

#[cfg(feature = "language-binding")]
#[doc(hidden)]
pub mod language_binding;

mod class_binding_manager;
mod combined_geometry;
mod direct_property;
mod ferro_internal_exception;
pub(crate) use ferroui_platform_core::ferro_locator;
mod ferro_object;
mod ferro_object_extensions;
mod ferro_property;
mod ferro_property_changed_event_args;
mod ferro_property_metadata;
mod ferro_property_registry;
mod i_data_context_provider;
mod i_named;
mod i_support_initialize;
mod markup_types;
pub use ferroui_rendering_contracts::pixel_region;
mod property_change_handler;
mod register_types;
mod rust_paths;
mod rotate_3d_transform;
mod styled_element;
mod styled_element_extensions;
mod styled_property;
mod styled_value;
mod type_system;
mod element_ref;
mod visual;
mod visual_tree_attachment_event_args;

/// Registers `ferroui-base` hooks into lower standalone crates (`ferroui-platform-core`,
/// `ferroui-rendering-contracts`, `ferroui-compositor`), including the `MediaContext`
/// default compositor scheduler. Idempotent and safe to call before `Compositor::new`.
#[doc(hidden)]
pub fn ensure_platform_core_hooks() {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        ferroui_platform_core::register_log_source_type_name(|source| {
            source.downcast_ref::<FerroObject>().map(|object| object.get_type().name())
        });
        type_names::install_resolver();
        #[cfg(any(test, feature = "testing", feature = "language-binding"))]
        ferroui_compositor::ensure_compositor_hooks();
        ferroui_compositor::register_opaque_owner_hooks(&rendering::composition::OPAQUE_OWNER_HOOKS);
        ferroui_compositor::register_mutable_resource_hooks(&media::MUTABLE_RESOURCE_HOOKS);
        ferroui_compositor::register_default_compositor_scheduler(|| media::MediaContext::instance().scheduler());
        ferroui_compositor::easings::register_spline_easing_parse_hooks(&animation::easings::SPLINE_EASING_PARSE_HOOKS);
        #[cfg(any(test, feature = "full-reflection"))]
        {
            ferroui_rendering_contracts::markup_shims::register_brush_parser(media::Brush::parse);
            ferroui_rendering_contracts::markup_shims::register_effect_parser(media::effects::Effect::parse);
        }
        #[cfg(any(test, feature = "testing", feature = "language-binding"))]
        ferroui_rendering_contracts::rendering::scene3d::register_scene3d_brush_content_recorder(
            rendering::scene3d::record_brush_content,
        );
        #[cfg(feature = "language-binding")]
        {
            ferroui_platform_core::utilities::register_extra_asset_scheme_predicate(language_binding::is_asset_scheme);
            ferroui_platform_core::platform::register_foreign_asset_lookup(language_binding::asset);
        }
    });
}

pub use class_binding_manager::ClassBindingManager;
pub use direct_property::{DirectProperty, DirectPropertyBase};
pub use ferro_internal_exception::FerroInternalError;
pub use ferroui_platform_core::{
    FerroLocator, IFerroDependencyResolver, LocatorExtensions, RegistrationHelper, ServiceHandle,
};
pub use ferro_object::{FerroObject, FerroObjectImpl, FerroObjectImplExt, FerroObjectVTable, DEVELOPMENT_OBJECT_BYTES};
pub use ferro_object_extensions::{to_binding, FerroObjectExtensions, ObjectPropertyChangedObservable, TypedProperty};
pub use ferro_property::{
    AnyValue, BoxedValue, DoNothingType, FerroProperty, NotifyingCallback, PropertyChangedObservable,
    PropertyValue, StyledPropertyOptions, UnsetValueType,
};
#[doc(hidden)]
pub use ferro_property::{
    __property_first_use, __FirstUse, __NoValueConversions, __NoValueMarkup, __PropertyProbe, __UsedValueType,
    __ValueConversions, __ValueMarkup,
};
pub use ferro_property_changed_event_args::{FerroPropertyChangedEventArgs, OwnedFerroPropertyChangedEventArgs};
pub use property_change_handler::PropertyChangeHandler;
pub use ferro_property_metadata::{
    CoerceValueCallback, DirectPropertyMetadata, FerroPropertyMetadata, StyledPropertyMetadata,
};
pub use ferro_property_registry::{FerroPropertyRegistry, Registrable};
pub use i_data_context_provider::IDataContextProvider;
pub use i_named::INamed;
pub use i_support_initialize::{ISupportInitialize, InitializationError};
pub use ferroui_geometry::{
    CornerRadius, Matrix, MatrixDecomposed, PixelPoint, PixelRect, PixelSize, PixelVector, Point, Rect,
    RelativePoint, RelativeRect, RelativeScalar, RelativeUnit, RenderTargetCorruptedError,
    RenderTargetNotReadyError, RoundedRect, Size, Thickness, Vector, Vector3D,
};
pub use pixel_region::{
    PixelRegion, PixelRegionBand, PixelRegionBands, PixelRegionLtrbRects, PixelRegionOp, PixelRegionRects,
};
pub use metadata::IServiceProvider;
pub use register_types::register_types;
#[cfg(feature = "testing")]
#[doc(hidden)]
pub use register_types::registered_type_list;
pub use styled_element::{StyledElement, StyledElementImpl, StyledElementImplExt, StyledElementVTable};
pub use styled_property::{AttachedProperty, StyledProperty};
pub use ferroui_system::{EnumMembers, EnumValue, StoredShared, StyledValue};
#[doc(no_inline)]
pub use ferroui_system::{styled_enum, styled_value};
#[doc(hidden)]
pub use ferroui_system::{__shared_storage, __styled_enum, __styled_enum_variant};
pub use element_ref::ElementRef;
pub use type_system::{
    __change_handler_layer, __forwards_cold_group, __forwards_to_parent, __parent_vtable_part, __register_class, __vtable_prefix, cast_this, constructor, ferro_override, instantiate, instantiate_in, instantiate_with, parent_vtable, type_kinds, ClassDefaults, DefaultConstructible, IntoRef,
    ChangeHandlerLayer, InheritedReaction, InheritedReactions, Nullable, ObjectType, Ref, StaticType, Subclassable, TypeIdentity, TypeInfo, TypeNotFound,
    Upcast, WeakRef,
};
#[cfg(feature = "tagged-weak-references")]
pub use type_system::WEAK_REFERENCE_TAG;
pub use visual::{
    ScalarTransition, Vector3Transition, Vector3TransitionComponents, Visual, VisualImpl, VisualImplExt, VisualVTable,
};
pub use visual_tree_attachment_event_args::VisualTreeAttachmentEventArgs;

#[cfg(test)]
mod constructor_tests;
#[cfg(test)]
mod ferro_object_tests;
#[cfg(test)]
mod flow_direction_tests;
#[cfg(test)]
mod lean_formal_tests;

#[cfg(test)]
mod tree_tests;
#[cfg(test)]
mod visual_render_tests;
#[cfg(test)]
mod tests;
