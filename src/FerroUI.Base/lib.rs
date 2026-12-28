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
pub mod logging;
pub mod logical_tree;
pub mod media;
pub mod metadata;
pub mod numerics;
pub mod platform;
pub mod reactive;
pub mod rendering;
mod stored_call;
pub mod styling;
pub mod threading;
pub mod utilities;
pub mod visual_tree;

#[doc(hidden)]
pub mod property_store;

#[doc(hidden)]
pub mod refusal;

#[doc(hidden)]
pub mod type_names;

#[cfg(feature = "language-binding")]
#[doc(hidden)]
pub mod language_binding;

mod class_binding_manager;
mod combined_geometry;
mod direct_property;
mod ferro_internal_exception;
mod ferro_locator;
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
mod pixel_region;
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

pub use class_binding_manager::ClassBindingManager;
pub use direct_property::{DirectProperty, DirectPropertyBase};
pub use ferro_internal_exception::FerroInternalError;
pub use ferro_locator::{FerroLocator, IFerroDependencyResolver, LocatorExtensions, RegistrationHelper, ServiceHandle};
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
    __change_handler_layer, __forwards_to_parent, __parent_vtable_part, __register_class, __vtable_prefix, cast_this, constructor, instantiate, instantiate_in, instantiate_with, parent_vtable, type_kinds, ClassDefaults, DefaultConstructible, IntoRef,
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
