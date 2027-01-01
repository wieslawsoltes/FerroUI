//! Runtime type information and the class model of the object hierarchy.
//!
//! The framework is a deep single-inheritance class hierarchy with virtual
//! members. It is modelled as follows:
//!
//! * A class is a `#[repr(C)]` struct whose first field, `base`, is its base
//!   class. It derefs to the base, so inherited members are reached through
//!   auto-deref with static dispatch and no runtime cost.
//! * Objects live on the heap behind [`Ref<T>`], a reference-counted handle
//!   that can be upcast to any base class for free and downcast with a runtime
//!   check, like an object reference in a managed language.
//! * Virtual members are declared once with [`ferro_class!`]. For each class
//!   that introduces virtuals this generates a `<Class>Impl` trait whose
//!   associated functions are the overridable members. A subclass overrides a
//!   member by implementing the function; members it does not implement fall
//!   through to the nearest base class that does, and an override can call
//!   its base implementation with `parent_<member>`.
//! * Dispatch goes through one per-class table of function pointers. An
//!   object holds a single pointer to the table of its most-derived class.
//! * The slot of a member a class does not override holds the implementation
//!   the member falls through to, where the class states what it overrides
//!   ([`ferro_impl_classes!`], [`ferro_overrides!`]); otherwise it holds a
//!   function of the class that forwards to the table of its base class.
//!
//! All `unsafe` needed for this lives in this module and in the macros it
//! exports, and rests on two invariants that the macros establish and check
//! at compile time: a class struct starts with its base class at offset zero,
//! and a class's virtual table starts with its base class's virtual table.

use crate::metadata::{MarkupType, TypeOf};
use crate::{FerroObject, FerroProperty};
use std::any::TypeId;
use std::cell::Cell;
use std::collections::HashMap;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::ops::Deref;
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::{OnceLock, RwLock};

/// `construct_in` beside `construct`, `instantiate!`, and `#[ferro_override]`.
pub use ferroui_ident_macros::{constructor, ferro_override, instantiate};

/// The identity of a class: what a type check (`is::<T>()`, `cast::<T>()`,
/// `downcast_ref::<T>()`) compares. One static per class, made by
/// [`ferro_class!`]; the [`TypeInfo`] of the class points to it.
///
/// A type check names only this, not the [`TypeInfo`] of the class, whose
/// initialisation, constructor and markup metadata the linker then keeps
/// only when something uses them: checking whether an object is a
/// `RichTextBlock` does not link the rich text block into an application
/// that never creates one (#612).
pub struct TypeIdentity {
    name: &'static str,
}

impl TypeIdentity {
    /// The identity of the class `name`. Each class has its own static of
    /// this type; two identities are the same only if they are the same
    /// static.
    pub const fn new(name: &'static str) -> Self {
        Self { name }
    }

    /// The class with this identity, once it is known: after its initialisation on any thread
    /// or its registration with a table of types ([`TypeInfo::register`]). `None` before, when
    /// no object of the class exists. Reading it does not keep the class in the executable.
    ///
    /// It is looked up among the known types of the name; the identity itself stays constant
    /// data, which a constant may refer to.
    pub fn registered_type(&'static self) -> Option<&'static TypeInfo> {
        let registry = read_registry();
        let known = registry.by_name.get(self.name)?;
        known.iter().copied().find(|type_| type_.identity.is_some_and(|own| std::ptr::eq(own, self)))
    }

    /// The name of the class, for diagnostics.
    pub const fn name(&self) -> &'static str {
        self.name
    }
}

impl fmt::Debug for TypeIdentity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("TypeIdentity").field(&self.name).finish()
    }
}

/// The classes most type checks ask for, a bit each. A type carries the bits of all of them it derives from, so that such a check reads
/// one number instead of going from base to base. A class takes one with `const __KIND` beside its `ferro_class!`, and no class but the one
/// a bit is named after may take it.
#[doc(hidden)]
pub mod type_kinds {
    pub const FERRO_OBJECT: u16 = 1 << 0;
    pub const STYLED_ELEMENT: u16 = 1 << 1;
    pub const VISUAL: u16 = 1 << 2;
    pub const LAYOUTABLE: u16 = 1 << 3;
    pub const INTERACTIVE: u16 = 1 << 4;
    pub const INPUT_ELEMENT: u16 = 1 << 5;
    pub const CONTROL: u16 = 1 << 6;
    pub const TEMPLATED_CONTROL: u16 = 1 << 7;
    pub const CONTENT_CONTROL: u16 = 1 << 8;
    pub const PANEL: u16 = 1 << 9;
    pub const CONTENT_PRESENTER: u16 = 1 << 10;
    pub const ITEMS_CONTROL: u16 = 1 << 11;
    pub const TOP_LEVEL: u16 = 1 << 12;
}

/// Describes a class (or a non-instantiable type that owns attached
/// properties): its name, where it is declared, its base class, how to
/// initialise it and how to create an instance of it.
///
/// A `TypeInfo` is plain constant data, built by [`ferro_class!`] and
/// [`ferro_static_type!`].
#[derive(Clone, Copy)]
enum TypeHandles {
    Const([TypeId; 2]),
    Lazy(fn() -> [TypeId; 2]),
}

impl TypeHandles {
    #[inline]
    fn get(self) -> [TypeId; 2] {
        match self {
            Self::Const(ids) => ids,
            Self::Lazy(f) => f(),
        }
    }
}

pub struct TypeInfo {
    name: &'static str,
    base: Option<&'static TypeInfo>,
    identity: Option<&'static TypeIdentity>,
    module_path: &'static str,
    class_init: Option<fn()>,
    /// The default constructor, kept only with the type tables
    /// ([`with_constructor`](Self::with_constructor)).
    #[cfg(all(feature = "full-reflection", not(ferroui_bounded_reflection)))]
    constructor: Option<fn() -> Ref<FerroObject>>,
    /// The registration of the properties the type registers on their first
    /// use, kept only with the tables of types
    /// ([`with_first_use_properties`](Self::with_first_use_properties)).
    #[cfg(any(all(feature = "full-reflection", not(ferroui_bounded_reflection)), test))]
    first_use_properties: Option<fn()>,
    /// The size of the virtual table of the class ([`with_table_size`](Self::with_table_size)).
    #[cfg(feature = "language-binding")]
    table_size: usize,
    /// The change handler in the virtual table of the class ([`with_change_handler`](Self::with_change_handler)).
    #[cfg(feature = "language-binding")]
    change_handler: Option<crate::language_binding::Handler>,
    handles: Option<TypeHandles>,
    #[cfg(not(ferroui_no_reflection))]
    handle_registration: Option<fn()>,
    interfaces: &'static [TypeOf],
    #[cfg(not(ferroui_no_reflection))]
    markup: Option<&'static MarkupType>,
    /// What the change handlers of the class itself do with an inherited value
    /// ([`ChangeHandlerLayer`]).
    change_handlers: ChangeHandlerLayer,
    /// The classes of [`type_kinds`] that this type is or derives from.
    kinds: u16,
}

/// What the change handlers of one class (`on_property_changed` and
/// `on_property_changed_core` of its [`FerroObjectImpl`](crate::FerroObjectImpl), not those of
/// its base classes) do with a change of an inherited value that reaches an object from an
/// ancestor. An addition (FerroUI deviation, desktop-performance.md section 9.101): where no
/// class of an object reacts and nothing listens, the change is not raised on the object.
#[doc(hidden)]
#[derive(Clone, Copy)]
pub enum ChangeHandlerLayer {
    /// The class overrides neither member.
    Absent,
    /// The class states what its handlers react to.
    Stated(InheritedReactions),
    /// Nothing is known of the handlers: they may react to any change.
    Unknown,
}

/// What the change handlers of a class react to among the inherited values that reach its
/// objects from an ancestor: stated in the block of
/// [`ferro_overrides!`](crate::ferro_overrides) that holds the handlers.
///
/// ```ignore
/// ferro_overrides! { impl FerroObjectImpl for Border {
///     inherited_reactions: InheritedReactions::to(|property| (property.name() == "UseLayoutRounding").into());
///
///     fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
///         // ..
///     }
/// } }
/// ```
///
/// The statement is a promise: for a property it answers [`InheritedReaction::Never`] to, the
/// handlers of the class do nothing but call those of the base class, and for one it answers
/// [`InheritedReaction::While`] to, they do nothing else for an object the question is `false`
/// for. A class that states nothing is taken to react to every property.
#[derive(Clone, Copy)]
pub struct InheritedReactions {
    property: fn(&'static FerroProperty) -> InheritedReaction,
    /// The statement holds for the properties that do not inherit too.
    #[cfg(feature = "language-binding")]
    every: bool,
}

/// What the change handlers of a class do with a change of one inherited property
/// ([`InheritedReactions`]).
#[derive(Clone, Copy)]
pub enum InheritedReaction {
    /// Nothing but calling the handlers of the base class.
    Never,
    /// They react, or may.
    Always,
    /// They react for an object only while the question is `true` for it: a state of the object
    /// (the transitions of an animatable, the listeners of an event), which may be one for the
    /// property the question names. It is only asked for objects of the class that states it and
    /// of classes derived from it.
    While(fn(&FerroObject, &'static FerroProperty) -> bool),
}

impl From<bool> for InheritedReaction {
    fn from(reacts: bool) -> Self {
        if reacts {
            Self::Always
        } else {
            Self::Never
        }
    }
}

impl InheritedReactions {
    /// The handlers of the class do nothing with any inherited value.
    pub const NONE: Self = Self::to(|_| InheritedReaction::Never);

    /// They do nothing with any inherited value but that of the layout rounding.
    pub const LAYOUT_ROUNDING: Self =
        Self::to(|property| if property.name() == "UseLayoutRounding" { InheritedReaction::Always } else { InheritedReaction::Never });

    /// The reaction of the handlers to each inherited property. The answer for a property
    /// never changes.
    pub const fn to(property: fn(&'static FerroProperty) -> InheritedReaction) -> Self {
        Self {
            property,
            #[cfg(feature = "language-binding")]
            every: false,
        }
    }

    /// States the same for every property, also one that does not inherit: for a property answered with
    /// [`InheritedReaction::Never`] the handlers of the class do nothing with any change of it, wherever it comes from.
    #[doc(hidden)]
    pub const fn for_every_property(self) -> Self {
        Self {
            property: self.property,
            #[cfg(feature = "language-binding")]
            every: true,
        }
    }

    /// What the handlers of a class react to among all properties, stated for a language binding only (`binding_reactions` in
    /// [`ferro_overrides!`](crate::ferro_overrides)): without one there is only what is stated of inherited values, if anything is, and nothing of this
    /// is in the executable.
    #[doc(hidden)]
    pub const fn for_binding(property: fn(&'static FerroProperty) -> InheritedReaction, inherited: Option<Self>) -> Option<Self> {
        #[cfg(feature = "language-binding")]
        {
            let _ = inherited;
            Some(Self { property, every: true })
        }
        #[cfg(not(feature = "language-binding"))]
        {
            let _ = property;
            inherited
        }
    }

    /// The reaction to a change of `property`, wherever it comes from.
    #[cfg(feature = "language-binding")]
    pub(crate) fn reaction_to_any(&self, property: &'static FerroProperty) -> InheritedReaction {
        if self.every { (self.property)(property) } else { InheritedReaction::Always }
    }

    #[inline]
    pub(crate) fn reaction_to(&self, property: &'static FerroProperty) -> InheritedReaction {
        (self.property)(property)
    }
}

/// The layer of class `T`, from what its implementation of
/// [`FerroObjectImpl`](crate::FerroObjectImpl) states: which members it overrides and what
/// they react to. A constant function: the type information of the class evaluates it when
/// the class is compiled.
#[doc(hidden)]
pub const fn __change_handler_layer<T: crate::FerroObjectImpl>() -> ChangeHandlerLayer {
    let overrides = match T::__OVERRIDES {
        Some(overrides) => overrides,
        None => return ChangeHandlerLayer::Unknown,
    };
    if !__names(overrides, "on_property_changed") && !__names(overrides, "on_property_changed_core") {
        return ChangeHandlerLayer::Absent;
    }
    match T::__INHERITED_REACTIONS {
        Some(reactions) => ChangeHandlerLayer::Stated(reactions),
        None => ChangeHandlerLayer::Unknown,
    }
}

/// Whether `member` is one of `names`.
const fn __names(names: &[&str], member: &str) -> bool {
    let member = member.as_bytes();
    let mut index = 0;
    while index < names.len() {
        let name = names[index].as_bytes();
        if name.len() == member.len() {
            let mut at = 0;
            while at < name.len() && name[at] == member[at] {
                at += 1;
            }
            if at == name.len() {
                return true;
            }
        }
        index += 1;
    }
    false
}

impl TypeInfo {
    pub const fn new(name: &'static str, base: Option<&'static TypeInfo>) -> Self {
        Self {
            name,
            base,
            identity: None,
            module_path: "",
            class_init: None,
            #[cfg(all(feature = "full-reflection", not(ferroui_bounded_reflection)))]
            constructor: None,
            #[cfg(any(all(feature = "full-reflection", not(ferroui_bounded_reflection)), test))]
            first_use_properties: None,
            #[cfg(feature = "language-binding")]
            table_size: 0,
            #[cfg(feature = "language-binding")]
            change_handler: None,
            handles: None,
            #[cfg(not(ferroui_no_reflection))]
            handle_registration: None,
            interfaces: &[],
            #[cfg(not(ferroui_no_reflection))]
            markup: None,
            change_handlers: ChangeHandlerLayer::Unknown,
            kinds: match base {
                Some(base) => base.kinds,
                None => 0,
            },
        }
    }

    /// Gives the class its bit of [`type_kinds`], 0 for one that has none.
    #[doc(hidden)]
    pub const fn with_kind(mut self, kind: u16) -> Self {
        self.kinds |= kind;
        self
    }

    /// Whether this type is the class `T` or derives from it.
    #[inline]
    pub(crate) fn is<T: ObjectType>(&self) -> bool {
        if T::KIND != 0 {
            debug_assert_eq!(self.kinds & T::KIND != 0, self.derives_from(T::IDENTITY), "the kinds of a type are those of its bases");
            return self.kinds & T::KIND != 0;
        }
        self.derives_from(T::IDENTITY)
    }

    /// States the identity of the class ([`TypeIdentity`]): its own static,
    /// which type checks compare. Set by [`ferro_class!`] for every class.
    pub const fn with_identity(mut self, identity: &'static TypeIdentity) -> Self {
        self.identity = Some(identity);
        self
    }

    /// The identity of the class ([`TypeIdentity`]), what type checks compare;
    /// `None` for a type that is not a class.
    #[inline]
    pub fn identity(&self) -> Option<&'static TypeIdentity> {
        self.identity
    }

    /// Whether this type or a type it derives from is named `name`: the type check of a
    /// selector that knows a class by its name alone.
    pub fn is_or_derives_from_named(&self, name: &str) -> bool {
        let mut current = Some(self);
        while let Some(type_) = current {
            if type_.name == name {
                return true;
            }
            current = type_.base;
        }
        false
    }

    /// Whether this type is the class with the identity `identity` or derives
    /// from it: the type check of `is::<T>()` with `T::IDENTITY`, which, unlike
    /// [`is_assignable_from`](Self::is_assignable_from) with `T::TYPE`, does not
    /// keep the initialisation, the constructor and the markup metadata of `T`
    /// in the executable (#612).
    #[inline]
    pub fn derives_from(&self, identity: &'static TypeIdentity) -> bool {
        let mut current = Some(self);
        while let Some(type_) = current {
            if type_.identity.is_some_and(|candidate| std::ptr::eq(candidate, identity)) {
                return true;
            }
            current = type_.base;
        }
        false
    }

    /// States the Rust module that declares the type (`module_path!()` at
    /// the declaration). The markup-facing [`namespace`](Self::namespace) is
    /// derived from it.
    pub const fn with_module_path(mut self, module_path: &'static str) -> Self {
        self.module_path = module_path;
        self
    }

    /// Attaches the static initialisation of the type: a function that,
    /// once per thread and after doing the same for the base type, registers
    /// what the type declares (handle casts, property definitions) and runs
    /// its static constructor.
    ///
    /// It is what lets code that only has the runtime type (a lookup of a
    /// property by owner type and name) initialise a type that has no
    /// instance yet.
    pub const fn with_class_init(mut self, class_init: fn()) -> Self {
        self.class_init = Some(class_init);
        self
    }

    /// Attaches the default constructor of the class: the function that
    /// creates an instance as its parameterless `new()` does.
    ///
    /// The type keeps it only with the tables of types (the feature
    /// `full-reflection` of this crate, which the run-time XAML loader, the
    /// designer, DevTools and hot reload enable): those builds create any
    /// class by reflection. Without the feature the constructor is dropped
    /// here, so a runtime type names no constructor and the linker leaves out
    /// the constructor of every class the application never creates (#612,
    /// B3). The decision is made by the features of this crate, wherever the
    /// class is declared: [`ferro_class!`] passes the constructor to this
    /// function in the crate of the class. Code that names the class creates
    /// it statically ([`DefaultConstructible`]), or makes its constructor
    /// reachable by reflection with
    /// [`register_constructor`](Self::register_constructor).
    #[cfg(all(feature = "full-reflection", not(ferroui_bounded_reflection)))]
    pub const fn with_constructor(mut self, constructor: Option<fn() -> Ref<FerroObject>>) -> Self {
        self.constructor = constructor;
        self
    }

    /// Without the tables of types the constructor is not kept; see the
    /// other definition.
    #[cfg(not(all(feature = "full-reflection", not(ferroui_bounded_reflection))))]
    pub const fn with_constructor(self, constructor: Option<fn() -> Ref<FerroObject>>) -> Self {
        let _ = constructor;
        self
    }

    /// Attaches the registration of the properties the type registers on
    /// their first use rather than with its static initialisation: the
    /// `on_first_use` list of its [`ferro_properties!`] block, which a build
    /// that never uses them does not link.
    ///
    /// The type keeps it only with the tables of types (the feature
    /// `full-reflection` of this crate), as it keeps its default constructor
    /// ([`with_constructor`](Self::with_constructor)). The lookups of the
    /// property registry then register such a property before they answer
    /// ([`ensure_first_use_properties`](Self::ensure_first_use_properties)),
    /// so that markup loaded at run time, the run-time type system and the
    /// tools find it by owner type and name as they find the other properties
    /// of the type. Creating an instance does not register it. Without the
    /// feature the registration is dropped here and nothing names it: such a
    /// property is known once it is used. [`ferro_class!`] and
    /// [`ferro_static_type!`] pass it to this function in the crate of the
    /// type.
    #[cfg(any(all(feature = "full-reflection", not(ferroui_bounded_reflection)), test))]
    pub const fn with_first_use_properties(mut self, register: Option<fn()>) -> Self {
        self.first_use_properties = register;
        self
    }

    /// Without the tables of types the registration of the properties
    /// registered on first use is not kept; see the other definition.
    #[cfg(not(any(all(feature = "full-reflection", not(ferroui_bounded_reflection)), test)))]
    pub const fn with_first_use_properties(self, register: Option<fn()>) -> Self {
        let _ = register;
        self
    }

    /// States the size of the virtual table of the class, which a binding that makes a copy of the table with
    /// functions of its own has to know. Only with the feature `language-binding`. Set by [`ferro_class!`] for
    /// every class.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "language-binding"), allow(unused_mut, unused_variables))]
    pub const fn with_table_size(mut self, size: usize) -> Self {
        #[cfg(feature = "language-binding")]
        {
            self.table_size = size;
        }
        self
    }

    /// The size of the virtual table of the class; none for a type that is no class, and for a class made at run
    /// time, which has the table of the class it derives from.
    #[cfg(feature = "language-binding")]
    pub fn table_size(&self) -> Option<usize> {
        (self.table_size != 0).then_some(self.table_size)
    }

    /// States the change handler of the class (`on_property_changed` of its [`FerroObjectImpl`](crate::FerroObjectImpl)), where it has one and
    /// overrides nothing that is called before it. Only with the feature `language-binding`. Set by [`ferro_class!`] for every class.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "language-binding"), allow(unused_mut))]
    pub const fn with_change_handler<T: crate::FerroObjectImpl>(mut self) -> Self {
        #[cfg(feature = "language-binding")]
        if let Some(overrides) = T::__OVERRIDES {
            if __names(overrides, "on_property_changed") && !__names(overrides, "on_property_changed_core") {
                // SAFETY: the handler of a class is only called for its objects (`language_binding::find_layers`).
                self.change_handler = Some(|this, change| T::on_property_changed(unsafe { cast_this::<crate::FerroObject, T>(this) }, change));
            }
        }
        self
    }

    /// The change handler of the class itself. `None` for one that overrides none, or of which that is not known, and for one that hears a change
    /// before its handler is called.
    #[cfg(feature = "language-binding")]
    pub(crate) fn change_handler(&self) -> Option<crate::language_binding::Handler> {
        self.change_handler
    }

    /// States the Rust types of the handle of the class and of its nullable
    /// form (`Ref<T>`, `Option<Ref<T>>`), which makes the class findable by
    /// the type of a value ([`find_by_handle`](Self::find_by_handle)).
    pub const fn with_handles(mut self, handles: fn() -> [TypeId; 2]) -> Self {
        self.handles = Some(TypeHandles::Lazy(handles));
        self
    }

    /// States the Rust handle `TypeId`s directly as compile-time constants (Rust 1.101.0 `const TypeId::of`),
    /// avoiding a per-class closure function and relocation.
    #[doc(hidden)]
    pub const fn with_const_handles(mut self, handles: [TypeId; 2]) -> Self {
        self.handles = Some(TypeHandles::Const(handles));
        self
    }

    /// States the registration of the handle of the class with the untyped
    /// value conversions
    /// ([`ValueTypes::register_object`](crate::data::core::ValueTypes::register_object)
    /// of the class): what makes `Ref<T>` an object handle and
    /// `Option<Ref<T>>` its nullable form. The initialisation of the class
    /// makes it on the thread that initialises the class; a class of a table
    /// of types ([`register_all`](Self::register_all)) has it on every thread,
    /// initialised or not, because a property of another class may hold the
    /// null of its handle before anything creates an instance of it.
    #[cfg(not(ferroui_no_reflection))]
    pub const fn with_handle_registration(mut self, handle_registration: fn()) -> Self {
        self.handle_registration = Some(handle_registration);
        self
    }

    #[cfg(ferroui_no_reflection)]
    pub const fn with_handle_registration(self, _handle_registration: fn()) -> Self {
        self
    }

    /// States the interface handles the class declares
    /// ([`ferro_class_info!`], `interfaces`).
    pub const fn with_interfaces(mut self, interfaces: &'static [TypeOf]) -> Self {
        self.interfaces = interfaces;
        self
    }

    /// Attaches the markup metadata of the class ([`ferro_class_info!`],
    /// `markup`).
    #[cfg(not(ferroui_no_reflection))]
    pub const fn with_markup(mut self, markup: Option<&'static MarkupType>) -> Self {
        self.markup = markup;
        self
    }

    #[cfg(ferroui_no_reflection)]
    pub const fn with_markup(self, _markup: Option<&'static MarkupType>) -> Self {
        self
    }

    /// States what the change handlers of the class itself do with an inherited value
    /// ([`ChangeHandlerLayer`]). Set by [`ferro_class!`] for every class, from the
    /// implementation of its `FerroObjectImpl`.
    #[doc(hidden)]
    pub const fn with_change_handler_layer(mut self, layer: ChangeHandlerLayer) -> Self {
        self.change_handlers = layer;
        self
    }

    #[inline]
    pub(crate) fn change_handler_layer(&self) -> ChangeHandlerLayer {
        self.change_handlers
    }

    /// The class name, without namespace.
    #[inline]
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// The direct base class, if any.
    #[inline]
    pub fn base_type(&self) -> Option<&'static TypeInfo> {
        self.base
    }

    /// The Rust module that declares the type, as `module_path!()` spells
    /// it (`ferroui_base::media::solid_color_brush`). Empty for a type whose
    /// runtime type was written by hand.
    #[inline]
    pub fn module_path(&self) -> &'static str {
        self.module_path
    }

    /// The dotted, markup-facing namespace of the type (`FerroUI.Media`).
    ///
    /// Namespaces are declared once per module, not per class: a crate maps
    /// its module paths to namespaces with [`TypeInfo::register_namespaces`]
    /// (from its `register_types()` function), and the namespace of a type
    /// is the one registered for the longest prefix of its
    /// [`module_path`](Self::module_path). Empty when no prefix is
    /// registered.
    pub fn namespace(&self) -> &'static str {
        let registry = read_registry();
        registry.namespace_of(self.module_path)
    }

    /// The dotted namespace registered for a Rust module path; see
    /// [`namespace`](Self::namespace).
    pub fn namespace_of_module(module_path: &str) -> &'static str {
        read_registry().namespace_of(module_path)
    }

    /// The namespace-qualified name of the type (`FerroUI.Media.Brush`).
    pub fn full_name(&self) -> String {
        match self.namespace() {
            "" => self.name.to_string(),
            namespace => format!("{namespace}.{}", self.name),
        }
    }

    /// Whether the type has a static initialisation of its own
    /// ([`with_class_init`](Self::with_class_init)).
    #[cfg(feature = "compiler-metadata")]
    pub(crate) fn has_class_init(&self) -> bool {
        self.class_init.is_some()
    }

    /// Ensures the static initialisation of the type and of its base types
    /// has run on the current thread: handle casts and property definitions
    /// are registered (properties in declaration order) and the static
    /// constructors have run, base types first. Does nothing after the first
    /// call on a thread.
    ///
    /// Called when the first instance of a class is created, when a property
    /// accessor of the type is first called and by the property registry when
    /// it is asked about the type; call it directly where the static
    /// constructor of a type must have run before none of these happened.
    ///
    /// The properties a type registers on their first use (the `on_first_use`
    /// list of its [`ferro_properties!`] block) are not registered here; see
    /// [`ensure_first_use_properties`](Self::ensure_first_use_properties).
    #[inline]
    pub fn ensure_class_init(&self) {
        let mut current = Some(self);
        while let Some(type_) = current {
            if let Some(class_init) = type_.class_init {
                // An initialiser initialises its base types itself.
                class_init();
                return;
            }
            current = type_.base;
        }
    }

    /// Registers, on the current thread, the properties the type and its base
    /// types register on their first use (the `on_first_use` lists of their
    /// [`ferro_properties!`] blocks), after their static initialisation. Each
    /// is registered once, as its accessor registers it.
    ///
    /// Only with the tables of types (the feature `full-reflection` of this
    /// crate, [`with_first_use_properties`](Self::with_first_use_properties));
    /// without them it does nothing, and such a property is known once it is
    /// used. The lookups of the property registry call it with
    /// [`ensure_class_init`](Self::ensure_class_init), so that reflection
    /// lists and finds such a property as it does the others; creating an
    /// instance does not call it.
    #[inline]
    pub fn ensure_first_use_properties(&self) {
        #[cfg(any(all(feature = "full-reflection", not(ferroui_bounded_reflection)), test))]
        {
            let mut current = Some(self);
            while let Some(type_) = current {
                if let Some(register) = type_.first_use_properties {
                    register();
                }
                current = type_.base;
            }
        }
    }

    /// The default constructor of the class (see [`ferro_class_info!`]):
    /// creates an instance as the parameterless `new()` of the class does.
    ///
    /// With the tables of types (the feature `full-reflection`), the constructor
    /// of every class that declares one. Without them a runtime type names
    /// no constructor ([`with_constructor`](Self::with_constructor)): this is
    /// the constructor registered for the class with
    /// [`register_constructor`](Self::register_constructor), if any, and
    /// `None` otherwise. Code that names the class creates it with
    /// [`DefaultConstructible::new_instance`] instead.
    pub fn default_constructor(&self) -> Option<fn() -> Ref<FerroObject>> {
        self.stored_constructor().or_else(|| {
            let key = self as *const TypeInfo as usize;
            read_registry().constructors.get(&key).copied()
        })
    }

    /// Creates an instance with the default constructor of the class
    /// ([`default_constructor`](Self::default_constructor)). `None` if the
    /// class has none (abstract classes, classes that need constructor
    /// arguments, non-instantiable types) and, without the tables of types,
    /// if no constructor is registered for it.
    pub fn create_instance(&self) -> Option<Ref<FerroObject>> {
        self.default_constructor().map(|constructor| constructor())
    }

    /// Makes the default constructor of the class `T` reachable through its
    /// runtime type: after this call, [`default_constructor`](Self::default_constructor)
    /// and [`create_instance`](Self::create_instance) of `T::TYPE` create an
    /// instance of `T`, with or without the tables of types. Returns
    /// `T::TYPE`.
    ///
    /// For code that names a class statically and hands its runtime type to
    /// something that creates it by reflection: compiled markup giving
    /// `{x:Type local:Page}` to a frame (`Frame.SourcePageType`,
    /// `Frame.Navigate`), or an application whose view locator creates the
    /// views it registers by name. Only the constructors of the classes named
    /// here are linked (#612, B3). With the tables of types the runtime type
    /// already carries the constructor and nothing is registered.
    pub fn register_constructor<T: DefaultConstructible>() -> &'static TypeInfo {
        fn construct<T: DefaultConstructible>() -> Ref<FerroObject> {
            T::new_instance().upcast::<FerroObject>()
        }
        let type_ = T::TYPE;
        Self::register_constructor_of(type_, construct::<T>);
        type_
    }

    /// Makes `constructor` the default constructor of `type_`, as
    /// [`register_constructor`](Self::register_constructor) does for a class it
    /// names statically: for a type made at run time (a class another language
    /// registers through the C ABI), whose constructor is a function of its
    /// own. Without the tables of types the type carries no constructor, so
    /// this is what [`create_instance`](Self::create_instance) finds. A type
    /// that carries one (with the tables), or one registered before, keeps it.
    pub fn register_constructor_of(type_: &'static TypeInfo, constructor: fn() -> Ref<FerroObject>) {
        if type_.stored_constructor().is_none() {
            write_registry().constructors.entry(type_ as *const TypeInfo as usize).or_insert(constructor);
        }
    }

    /// The default constructor the type carries: the declared one with the
    /// tables of types, none without them.
    #[inline]
    fn stored_constructor(&self) -> Option<fn() -> Ref<FerroObject>> {
        #[cfg(all(feature = "full-reflection", not(ferroui_bounded_reflection)))]
        {
            self.constructor
        }
        #[cfg(not(all(feature = "full-reflection", not(ferroui_bounded_reflection))))]
        {
            None
        }
    }

    /// The Rust type of the handle of the class (`Ref<T>`). `None` for types
    /// that are not classes.
    pub fn handle(&self) -> Option<TypeId> {
        self.handles.map(|handles| handles.get()[0])
    }

    /// The Rust type of the nullable handle of the class (`Option<Ref<T>>`).
    pub fn nullable_handle(&self) -> Option<TypeId> {
        self.handles.map(|handles| handles.get()[1])
    }

    /// The interface handles the class itself declares with
    /// [`ferro_class_info!`] (not the ones of its base classes).
    #[inline]
    pub fn interfaces(&self) -> &'static [TypeOf] {
        self.interfaces
    }

    /// The markup metadata the class itself declares with
    /// [`ferro_class_info!`]: its content property, plain properties,
    /// methods, events and attributes. `None` for a class that declares
    /// none; the metadata of its base classes still applies to it.
    #[inline]
    pub fn markup(&self) -> Option<&'static MarkupType> {
        #[cfg(not(ferroui_no_reflection))]
        {
            self.markup
        }
        #[cfg(ferroui_no_reflection)]
        {
            None
        }
    }

    /// The name of the content property of the class: the one it declares,
    /// or else the one of the nearest base class that declares one.
    pub fn content_property(&self) -> Option<&'static str> {
        let mut current = Some(self);
        while let Some(type_) = current {
            if let Some(content) = type_.markup().and_then(|m| m.content_property) {
                return Some(content);
            }
            current = type_.base;
        }
        None
    }

    /// The properties registered on the type and its base types (styled,
    /// direct and the attached properties the type owns), each type's in
    /// declaration order, most derived type first. Initialises the type if
    /// needed, so no instance has to exist.
    pub fn properties(&'static self) -> Rc<Vec<&'static FerroProperty>> {
        crate::FerroPropertyRegistry::instance().get_registered(self)
    }

    /// Finds a property registered on the type or its base types by name.
    /// Initialises the type if needed.
    pub fn find_property(&'static self, name: &str) -> Option<&'static FerroProperty> {
        crate::FerroPropertyRegistry::instance().find_registered(self, name)
    }

    /// Adds a type to the process-wide table of known types, making it
    /// discoverable with [`find`](Self::find) and
    /// [`find_by_name`](Self::find_by_name). Registering a type again does
    /// nothing.
    ///
    /// Types register themselves when they are initialised on a thread; a
    /// crate's `register_types()` function registers all of its types up
    /// front so that types that were never used are known too.
    pub fn register(type_: &'static TypeInfo) {
        if read_registry().contains(type_) {
            return;
        }
        write_registry().insert(type_);
        // As for the types of a table: see `register_all`.
        #[cfg(not(ferroui_no_reflection))]
        if let Some(handle_registration) = type_.handle_registration {
            crate::data::core::ValueTypes::register_global(handle_registration);
        }
    }

    /// Registers several types; see [`register`](Self::register).
    ///
    /// The handle of each class is registered with the untyped value
    /// conversions of every thread as well
    /// ([`with_handle_registration`](Self::with_handle_registration)), when
    /// the thread next converts an untyped value: the nullable form of the
    /// handle of a class of a table is known whether or not the class has
    /// been initialised. A property typed with the handle of another class
    /// holds its null from the start (`Control.ContextMenu`), and what reads
    /// that value untyped (a binding, markup) must see null. The run-time
    /// XAML loader initialises a class when it reads it, which hid the
    /// difference; compiled markup names a class without initialising it.
    ///
    /// Always registers. An application registers its own types with this
    /// function; a crate of the framework registers its table of types with
    /// [`register_table`](Self::register_table).
    #[inline(always)]
    pub fn register_all(types: &[&'static TypeInfo]) {
        Self::register_all_tables(types);
    }

    /// Registers the table of types of a crate of the framework, at start-up
    /// from the crate's `register_types()` function; as
    /// [`register_all`](Self::register_all). Without the feature
    /// `full-reflection` the table is trimmed: this does nothing, and what only
    /// the table reaches is left out of the binary. An application registers
    /// its own types with [`register_all`](Self::register_all), which always
    /// registers.
    #[cfg(any(all(feature = "full-reflection", not(ferroui_bounded_reflection)), test))]
    #[inline(always)]
    pub fn register_table(types: &[&'static TypeInfo]) {
        Self::register_all_tables(types);
    }

    /// Trimmed (without `full-reflection`): the table is not kept.
    #[cfg(not(any(all(feature = "full-reflection", not(ferroui_bounded_reflection)), test)))]
    #[inline(always)]
    pub fn register_table(types: &[&'static TypeInfo]) {
        let _ = types;
    }

    fn register_all_tables(types: &[&'static TypeInfo]) {
        {
            let mut registry = write_registry();
            for type_ in types {
                registry.insert(type_);
            }
        }
        #[cfg(not(ferroui_no_reflection))]
        for type_ in types {
            if let Some(handle_registration) = type_.handle_registration {
                crate::data::core::ValueTypes::register_global(handle_registration);
            }
        }
    }

    /// Declares the namespaces of a crate's modules: pairs of a Rust module
    /// path (`"ferroui_base::media"`) and the dotted namespace of the types
    /// declared in that module and its submodules (`"FerroUI.Media"`). A
    /// longer module path overrides a shorter one, down to a single file.
    pub fn register_namespaces(namespaces: &[(&'static str, &'static str)]) {
        let mut registry = write_registry();
        for &(module_path, namespace) in namespaces {
            match registry.namespaces.iter_mut().find(|(m, _)| *m == module_path) {
                Some(entry) => entry.1 = namespace,
                None => registry.namespaces.push((module_path, namespace)),
            }
        }
    }

    #[cfg(feature = "compiler-metadata")]
    /// Declares the public Rust paths of classes: pairs of a class and the
    /// path another crate names it by (`"ferroui_controls::Border"`). The
    /// declaring module ([`module_path`](Self::module_path)) is often
    /// private, so the path cannot be derived from it; a crate records the
    /// table of its generated `rust_paths.rs` ([`ferro_rust_paths!`](crate::ferro_rust_paths))
    /// in its `register_types()`. The emitter of Rust source reads them;
    /// nothing else does.
    pub fn register_rust_paths(paths: &[(&'static TypeInfo, &'static str)]) {
        let mut registry = write_registry();
        for &(type_, path) in paths {
            registry.rust_paths.insert(type_ as *const TypeInfo as usize, (type_, path));
        }
    }

    #[cfg(feature = "compiler-metadata")]
    /// The public Rust path of the class
    /// ([`register_rust_paths`](Self::register_rust_paths)), if its crate
    /// recorded one.
    pub fn rust_path(&'static self) -> Option<&'static str> {
        read_registry().rust_paths.get(&(self as *const TypeInfo as usize)).map(|entry| entry.1)
    }

    #[cfg(feature = "compiler-metadata")]
    /// Every class with a registered public Rust path, with the path, in no
    /// particular order.
    pub fn all_rust_paths() -> Vec<(&'static TypeInfo, &'static str)> {
        read_registry().rust_paths.values().copied().collect()
    }

    /// Whether this build registers the tables of types of every crate of the framework at
    /// start-up (full reflection, the feature `full-reflection` of this crate, which
    /// `full-themes` and so the run-time XAML loader, hot reload, the designer and the tools
    /// enable): every class is then found by name and created by reflection. Without it
    /// (bounded reflection, the default, docs/binary-size.md, section 4.34) a type is found by
    /// name once the application registered it ([`register_all`](Self::register_all)) or used
    /// it (its class was initialised), and a miss is reported as [`TypeNotFound`].
    pub const FULL_REFLECTION: bool = cfg!(any(all(feature = "full-reflection", not(ferroui_bounded_reflection)), test));

    /// Whether this build looks types and their members up by name beyond its own uses: the
    /// feature `type-tables` of this crate (bounded or full reflection: the run-time XAML loader,
    /// hot reload, the designer, the tools, the behaviors' member lookup, the declarative View
    /// API) or `compiler-metadata` (the markup compiler, which resolves the names of compiled
    /// documents against the registered properties).
    ///
    /// A class may keep a property out of its static initialisation where this is `false` and
    /// register it on its first use instead, when the property is needed only by a feature the
    /// application opts into (`IsTextScaleFactorEnabled` of the text controls, #1829): a build
    /// that looks names up finds it as every other property, and compiled markup, which names the
    /// accessor of the property, registers it when it sets it. Without either feature a lookup
    /// by name finds such a property once it was used, as a type is found once it was used
    /// (docs/binary-size.md, section 4.34).
    pub const LOOKUP_BY_NAME: bool = cfg!(any(feature = "type-tables", feature = "compiler-metadata", test));

    /// Finds a known type by namespace and name.
    pub fn find(namespace: &str, name: &str) -> Option<&'static TypeInfo> {
        let registry = read_registry();
        let candidates = registry.by_name.get(name)?;
        candidates.iter().copied().find(|t| registry.namespace_of(t.module_path) == namespace)
    }

    /// Finds the known class whose handle (`Ref<T>`) or nullable handle
    /// (`Option<Ref<T>>`) is the Rust type `handle`. The flag tells whether
    /// it is the nullable handle.
    pub fn find_by_handle(handle: TypeId) -> Option<(&'static TypeInfo, bool)> {
        read_registry().by_handle.get(&handle).copied()
    }

    /// Finds a known type by name alone. `None` if no type or more than one
    /// type (in different namespaces) has the name.
    pub fn find_by_name(name: &str) -> Option<&'static TypeInfo> {
        let registry = read_registry();
        match registry.by_name.get(name)?.as_slice() {
            [type_] => Some(type_),
            _ => None,
        }
    }

    /// Every known type, in registration order.
    pub fn registered_types() -> Vec<&'static TypeInfo> {
        read_registry().types.clone()
    }

    /// Returns true if `other` is this type or derives from it.
    pub fn is_assignable_from(&self, other: &TypeInfo) -> bool {
        let mut current = Some(other);
        while let Some(t) = current {
            if std::ptr::eq(self, t) {
                return true;
            }
            current = t.base;
        }
        false
    }

    /// Returns true if this type is `other` or derives from it.
    #[inline]
    pub fn is_subclass_of(&self, other: &TypeInfo) -> bool {
        other.is_assignable_from(self)
    }
}

impl PartialEq for TypeInfo {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl Eq for TypeInfo {}

impl Hash for TypeInfo {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (self as *const TypeInfo as usize).hash(state)
    }
}

impl fmt::Debug for TypeInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name)
    }
}

impl fmt::Display for TypeInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name)
    }
}

/// A type looked up by name that this build does not know, as an error that says why
/// (docs/binary-size.md, section 4.34): with bounded reflection, the default, a type is known
/// once the application registered it or used it, and the message says how to register it or
/// to opt into full reflection; with full reflection no crate declares a type of the name.
///
/// What looks a type up by name reports a miss with this error instead of treating it as a
/// missing member: the attached owners of the behaviors and of the property paths of
/// storyboards.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeNotFound {
    name: String,
}

impl TypeNotFound {
    /// The error for the type `name` (a name alone, or with its namespace).
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into() }
    }

    /// The name that was looked up.
    pub fn name(&self) -> &str {
        &self.name
    }
}

impl fmt::Display for TypeNotFound {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if TypeInfo::FULL_REFLECTION {
            write!(f, "the type '{}' is not known: no registered crate declares a type of that name", self.name)
        } else {
            write!(
                f,
                "the type '{}' is not known: this build uses bounded reflection, which finds a type by name \
                 only once the application has registered it (TypeInfo::register_all) or used it; register \
                 the type, or enable the feature `full-reflection` of ferroui-base (docs/binary-size.md, \
                 section 4.34)",
                self.name
            )
        }
    }
}

impl std::error::Error for TypeNotFound {}

/// The process-wide table of known types. Runtime types are immutable
/// statics, so unlike the property registry the table is not per thread.
#[derive(Default)]
struct TypeRegistry {
    types: Vec<&'static TypeInfo>,
    by_name: HashMap<&'static str, Vec<&'static TypeInfo>>,
    by_handle: HashMap<TypeId, (&'static TypeInfo, bool)>,
    namespaces: Vec<(&'static str, &'static str)>,
    /// The public Rust paths of classes, by the address of their type.
    #[cfg(feature = "compiler-metadata")]
    rust_paths: HashMap<usize, (&'static TypeInfo, &'static str)>,
    /// The default constructors registered with
    /// [`TypeInfo::register_constructor`], by the address of their type.
    constructors: HashMap<usize, fn() -> Ref<FerroObject>>,
}

impl TypeRegistry {
    fn contains(&self, type_: &'static TypeInfo) -> bool {
        self.by_name.get(type_.name).is_some_and(|types| types.iter().any(|t| std::ptr::eq(*t, type_)))
    }

    fn insert(&mut self, type_: &'static TypeInfo) {
        if !self.contains(type_) {
            self.types.push(type_);
            self.by_name.entry(type_.name).or_default().push(type_);
            if let Some(handles) = type_.handles {
                let [handle, nullable] = handles.get();
                self.by_handle.insert(handle, (type_, false));
                self.by_handle.insert(nullable, (type_, true));
            }
        }
    }

    fn namespace_of(&self, module_path: &str) -> &'static str {
        let mut best: Option<(&'static str, &'static str)> = None;
        for &(prefix, namespace) in &self.namespaces {
            let matches = match module_path.strip_prefix(prefix) {
                Some(rest) => rest.is_empty() || rest.starts_with("::"),
                None => false,
            };
            if matches && best.is_none_or(|(b, _)| prefix.len() > b.len()) {
                best = Some((prefix, namespace));
            }
        }
        best.map_or("", |(_, namespace)| namespace)
    }
}

fn type_registry() -> &'static RwLock<TypeRegistry> {
    static REGISTRY: OnceLock<RwLock<TypeRegistry>> = OnceLock::new();
    REGISTRY.get_or_init(Default::default)
}

fn read_registry() -> std::sync::RwLockReadGuard<'static, TypeRegistry> {
    type_registry().read().unwrap_or_else(|e| e.into_inner())
}

fn write_registry() -> std::sync::RwLockWriteGuard<'static, TypeRegistry> {
    type_registry().write().unwrap_or_else(|e| e.into_inner())
}

/// A Rust type with an associated runtime [`TypeInfo`].
///
/// Implemented by all classes ([`ferro_class!`]) and by non-instantiable
/// types that own attached properties ([`ferro_static_type!`]).
pub trait StaticType: 'static {
    /// The runtime type.
    const TYPE: &'static TypeInfo;
}

/// What a type declares when it declares nothing: no default constructor,
/// no interface casts, no properties and an empty static constructor.
///
/// The class macros read the declarations of a type through the names below.
/// A type that declares one of them does so with an inherent item of the
/// same name (written by hand for [`static_constructor`](Self::static_constructor),
/// generated by [`ferro_properties!`](crate::ferro_properties) and
/// [`ferro_class_info!`] for the others), which takes precedence over this
/// trait; every other type falls back to it.
pub trait ClassDefaults {
    #[doc(hidden)]
    const __CONSTRUCTOR: Option<fn() -> Ref<FerroObject>> = None;

    #[doc(hidden)]
    const __INTERFACES: &'static [TypeOf] = &[];

    #[doc(hidden)]
    const __MARKUP: Option<&'static MarkupType> = None;

    #[doc(hidden)]
    const __FIRST_USE_PROPERTIES: Option<fn()> = None;

    #[doc(hidden)]
    const __KIND: u16 = 0;

    #[doc(hidden)]
    #[inline]
    fn __register_interfaces() {}

    /// `__register_interfaces` of a class that lists some. A class without any registers nothing, and its initialisation has no call for it.
    #[doc(hidden)]
    const __REGISTER_INTERFACES: Option<fn()> = None;

    #[doc(hidden)]
    #[inline]
    fn __register_properties() {}

    /// The static constructor of a type: work done once per thread, after
    /// the properties of the type are registered and before its first
    /// instance exists (class handlers, `affects_render`, metadata
    /// overrides).
    ///
    /// A class declares it as an inherent function in the module of its
    /// `ferro_class!`:
    ///
    /// ```ignore
    /// impl Border {
    ///     fn static_constructor() {
    ///         Self::affects_render::<Border>(&[Self::background_property().as_property()]);
    ///     }
    /// }
    /// ```
    ///
    /// It is never called by hand: the class initialisation calls it. Use
    /// `Border::TYPE.ensure_class_init()` to force the initialisation.
    #[inline]
    fn static_constructor() {}
}

impl<T: ?Sized> ClassDefaults for T {}

/// A class with a default constructor: the `new` part of [`ferro_class_info!`],
/// reached through the type rather than through its [`TypeInfo`].
///
/// Generic code that creates an instance of a class it names statically
/// (`PageType::of::<T>()` of `ferroui-controls`) calls this, so the compiler
/// checks that the class has a default constructor, and the constructor is
/// linked only where something creates the class (#612). Implemented by
/// [`ferro_class_info!`] for every class that declares `new`. It works with
/// and without the tables of types; the constructor a [`TypeInfo`] carries
/// ([`TypeInfo::default_constructor`]) exists only with them.
pub trait DefaultConstructible: ObjectType {
    /// Creates an instance as the parameterless `new()` of the class does.
    fn new_instance() -> Ref<Self>;
}

/// The part of a class initialisation that is the same for every class:
/// makes the type known by name and registers its handle type `Ref<T>` with
/// the untyped value conversions (as an object handle that casts to the
/// handles of its base classes and to its nullable form). The conversions
/// are registered when the thread first uses untyped conversions.
#[doc(hidden)]
#[inline]
pub fn __register_class<T: ObjectType>() {
    /// One function for all classes (docs/binary-size.md, section 4.40).
    #[cold]
    #[inline(never)]
    #[optimize(size)]
    fn register(class: &'static TypeInfo, handle: fn()) {
        TypeInfo::register(class);
        crate::data::core::ValueTypes::register_deferred(handle);
    }
    register(T::TYPE, crate::data::core::ValueTypes::register_object::<T>);
}

/// Access to the embedded base-class data of an object.
///
/// Implemented by [`ferro_class!`] for every ancestor of a class, so
/// `T: Upcast<U>` reads as "`T` is `U` or derives from it".
pub trait Upcast<T: ?Sized> {
    fn upcast(&self) -> &T;
}

/// Implemented by every class.
///
/// # Safety
///
/// Implemented only by [`ferro_class!`] (and by hand for the root class).
/// Implementors guarantee that:
///
/// * `Self` is `#[repr(C)]`-compatible with `Parent` at offset zero, i.e. a
///   pointer to `Self` is a valid pointer to every class in its ancestor
///   chain;
/// * `VTable` likewise starts with `Parent::VTable` at offset zero;
/// * values of `Self` are only created through [`instantiate`](fn@instantiate) (class structs
///   have a private `base` field and `construct`-style constructors that are
///   only meaningful inside `instantiate`).
pub unsafe trait ObjectType: StaticType + Upcast<FerroObject> + Sized {
    /// The base class. The root class is its own parent.
    type Parent: ObjectType;

    /// The virtual table of the class.
    type VTable: Copy + 'static;

    /// The virtual table of the class: [`Subclassable::VTABLE`] of the class
    /// for itself, a constant. What [`vtable`](Self::vtable) returns is a
    /// static holding it.
    #[doc(hidden)]
    const CLASS_VTABLE: Self::VTable;

    /// The identity of the class ([`TypeIdentity`]): what `is::<Self>()`,
    /// `cast::<Self>()` and `downcast_ref::<Self>()` compare. A type check names
    /// this rather than [`StaticType::TYPE`], so it does not keep the
    /// initialisation, the constructor and the markup metadata of the class in
    /// the executable (#612).
    const IDENTITY: &'static TypeIdentity;

    /// The bit of the class in [`type_kinds`], 0 for a class without one.
    #[doc(hidden)]
    const KIND: u16 = 0;

    /// The virtual table used by instances whose most-derived class is `Self`.
    fn vtable() -> &'static Self::VTable;

    /// The static initialisation of the class. The first call on a thread,
    /// after doing the same for the base class:
    ///
    /// 1. makes the type known by name ([`TypeInfo::find`]);
    /// 2. registers the handle type `Ref<Self>` and the interface handles the
    ///    class declares ([`ferro_class_info!`]) with the untyped value
    ///    conversions;
    /// 3. registers the properties of the class in declaration order
    ///    ([`ferro_properties!`](crate::ferro_properties));
    /// 4. runs the static constructor of the class
    ///    ([`ClassDefaults::static_constructor`]).
    ///
    /// Later calls only read a thread-local flag.
    ///
    /// Generated by `ferro_class!`. Called by [`instantiate`](fn@instantiate), so a class
    /// that has an instance on the thread is initialised, and through
    /// [`TypeInfo::ensure_class_init`] by property accessors and the property
    /// registry, for classes that have none.
    fn register_class();
}

/// Implemented by a class `C` for every class `T` that can derive from it:
/// `C`'s part of the virtual table with `T`'s overrides.
///
/// The table is a constant: every slot is known when the program is compiled
/// (the function of `T`, or the slot of the parent table that a member `T`
/// does not override forwards to), so a class's table is data in the
/// executable, not code that builds it at run time (#569).
pub trait Subclassable<T>: ObjectType {
    #[doc(hidden)]
    const VTABLE: Self::VTable;

    /// Whether `T` overrides any virtual member in `Self` or any ancestor of `Self`
    /// (or uses a plain `impl` whose overrides are unknown). When `false`, a leaf
    /// subclass can reuse `Parent::vtable()` with zero static VTable storage or relocations.
    #[doc(hidden)]
    const OVERRIDES_ANY: bool = true;
}

/// Reads the table `V` at the start of the table `P` of a derived class: the
/// tables are `#[repr(C)]` and start with the tables of all their ancestors
/// ([`ObjectType`]), so `V` is a prefix of `P`. Used where a constant table
/// takes a slot of its parent's table.
///
/// # Safety
///
/// `V` must be the table of `P`'s class or of one of its ancestors.
#[doc(hidden)]
pub const unsafe fn __vtable_prefix<P: Copy, V: Copy>(table: P) -> V {
    #[repr(C)]
    union Prefix<P: Copy, V: Copy> {
        whole: P,
        prefix: V,
    }
    assert!(std::mem::size_of::<V>() <= std::mem::size_of::<P>(), "virtual member has no base implementation");
    // SAFETY: by the contract `V` is a prefix of `P`, whose bytes are all
    // initialised (tables hold only pointers).
    unsafe { Prefix::<P, V> { whole: table }.prefix }
}

/// The table `V` at the start of the table of `T`'s parent class: the slots a
/// constant table takes from its parent. A function, so that a table names
/// its parent's table only where a slot forwards (the root class is its own
/// parent).
///
/// # Safety
///
/// `V` must be the table of `T`'s parent class or of one of its ancestors.
#[doc(hidden)]
pub const unsafe fn __parent_vtable_part<T: ObjectType, V: Copy>() -> V {
    // SAFETY: as the caller guarantees.
    unsafe { __vtable_prefix::<<T::Parent as ObjectType>::VTable, V>(<T::Parent as ObjectType>::CLASS_VTABLE) }
}


/// Reinterprets a reference to base class data as a reference to the derived
/// class `T`.
///
/// # Safety
///
/// `base` must be the base-class part of an object whose most-derived class
/// is `T` or derives from `T`.
#[doc(hidden)]
#[inline(always)]
pub unsafe fn cast_this<B, T>(base: &B) -> &T {
    &*(base as *const B as *const T)
}

/// Returns the virtual table of `T`'s parent class, viewed as the table type
/// `V` of the class that introduced the member being called.
///
/// Panics if the parent class has no `V`, i.e. when the class that introduced
/// a virtual member did not implement it itself.
#[doc(hidden)]
#[inline]
pub fn parent_vtable<T: ObjectType, V>() -> &'static V {
    // A parent class that is an ancestor of the class owning `V` has a
    // strictly smaller table (the owner adds at least the member being
    // called), so this check is exact. It is constant per instantiation.
    assert!(
        std::mem::size_of::<<T::Parent as ObjectType>::VTable>() >= std::mem::size_of::<V>(),
        "virtual member has no base implementation"
    );
    let table: *const <T::Parent as ObjectType>::VTable = <T::Parent as ObjectType>::vtable();
    // SAFETY: by the size argument above the parent class is the owner of `V`
    // or derives from it, and `ObjectType` guarantees that a class's table
    // starts with the tables of all of its ancestors.
    unsafe { &*(table as *const V) }
}

/// Whether the slot of `member` in the table of `T` takes the slot of the
/// table of `T`'s parent class, instead of a function of `T` that forwards
/// to it. `V` is the table of the class that introduced the member.
///
/// `overrides` is what the implementation of `T` states about itself
/// (`__OVERRIDES` of the implementation trait): `None` when it states
/// nothing, else the names of the members it overrides. A member that is
/// not among them has the default of the implementation trait, which calls
/// the same slot of the parent table and does nothing else, so the slot of
/// the parent is the same implementation with one call less.
///
/// The slot is not taken where the parent class has no table `V`: the class
/// that introduced a member has to implement it, and its default panics
/// when it is called (see [`parent_vtable`]), not when the table is built.
///
/// A constant function: the tables evaluate it when the class is compiled,
/// so a table is built without comparing names and the forwarding function
/// of a slot that is taken from the parent is not referenced.
#[doc(hidden)]
pub const fn __forwards_to_parent<T: ObjectType, V>(
    overrides: Option<&'static [&'static str]>,
    member: &str,
) -> bool {
    let overrides = match overrides {
        Some(overrides) => overrides,
        None => return false,
    };
    if std::mem::size_of::<<T::Parent as ObjectType>::VTable>() < std::mem::size_of::<V>() {
        return false;
    }
    let member = member.as_bytes();
    let mut index = 0;
    while index < overrides.len() {
        let name = overrides[index].as_bytes();
        if name.len() == member.len() {
            let mut at = 0;
            while at < name.len() && name[at] == member[at] {
                at += 1;
            }
            if at == name.len() {
                return false;
            }
        }
        index += 1;
    }
    true
}

/// Compile-time check for cold VTable sub-table sharing: returns `true` when `T`'s parent already
/// carries `V` and `T` states (`__OVERRIDES = Some(..)`) that it overrides none of `members`.
/// In that case `T`'s VTable directly inherits its parent's `&'static ColdVTable` pointer with
/// zero static data and zero relocations.
#[doc(hidden)]
pub const fn __forwards_cold_group<T: ObjectType, V>(
    overrides: Option<&'static [&'static str]>,
    members: &[&str],
) -> bool {
    let overrides = match overrides {
        Some(overrides) => overrides,
        None => return false,
    };
    if std::mem::size_of::<<T::Parent as ObjectType>::VTable>() < std::mem::size_of::<V>() {
        return false;
    }
    let mut m_idx = 0;
    while m_idx < members.len() {
        let member = members[m_idx].as_bytes();
        let mut o_idx = 0;
        while o_idx < overrides.len() {
            let name = overrides[o_idx].as_bytes();
            if name.len() == member.len() {
                let mut at = 0;
                while at < name.len() && name[at] == member[at] {
                    at += 1;
                }
                if at == name.len() {
                    return false;
                }
            }
            o_idx += 1;
        }
        m_idx += 1;
    }
    true
}

/// Intrusive reference-count header placed directly before every instantiated
/// `FerroObject` allocation (`language_binding::COUNTS == 16`).
#[repr(C)]
pub(crate) struct ObjectHeader {
    pub(crate) strong: Cell<usize>,
    pub(crate) weak: Cell<usize>,
}

/// Byte offset from `ObjectHeader` to the `T` / `FerroObject` payload (16 bytes on 64-bit).
pub(crate) const OBJECT_OFFSET: usize = std::mem::size_of::<ObjectHeader>();

/// Per-instantiated-class destruction & deallocation metadata stored at `header - 8`.
///
/// Only emitted for classes where `instantiate_in::<T>` is actually called, collapsing all
/// per-class `Rc::<T>::drop_slow` instantiations and `dyn Any` vtables into a single shared
/// `ferro_ref_drop_slow` / `ferro_weak_drop_slow` pair across the entire binary.
#[doc(hidden)]
pub struct ObjectLayout {
    drop_in_place: unsafe fn(*mut u8),
    object_size: u32,
    alloc_size: u32,
    alloc_align: u16,
    header_offset: u16,
}

impl ObjectLayout {
    const fn of<T: ObjectType>() -> Self {
        const { assert!(std::mem::align_of::<T>() <= OBJECT_OFFSET, "ObjectType alignment exceeds ObjectHeader size") };
        unsafe fn drop_erased<T>(ptr: *mut u8) {
            // SAFETY: called once when strong count reaches 0 on a valid `T` allocation.
            unsafe { std::ptr::drop_in_place(ptr.cast::<T>()) };
        }
        let align = std::mem::align_of::<T>();
        let alloc_align = if align > std::mem::size_of::<usize>() { align } else { std::mem::size_of::<usize>() };
        // Place `&'static ObjectLayout` at `header - 8`, `ObjectHeader` at `header + 0`,
        // and `T` at `header + OBJECT_OFFSET`, while keeping `T` aligned to `alloc_align`.
        let header_offset = if alloc_align > std::mem::size_of::<usize>() {
            alloc_align
        } else {
            std::mem::size_of::<usize>()
        };
        let raw_size = header_offset + OBJECT_OFFSET + std::mem::size_of::<T>();
        let alloc_size = (raw_size + alloc_align - 1) & !(alloc_align - 1);
        Self {
            drop_in_place: drop_erased::<T>,
            object_size: std::mem::size_of::<T>() as u32,
            alloc_size: alloc_size as u32,
            alloc_align: alloc_align as u16,
            header_offset: header_offset as u16,
        }
    }
}

#[inline(never)]
unsafe fn alloc_object_raw(layout: &'static ObjectLayout) -> NonNull<ObjectHeader> {
    let alloc_layout =
        unsafe { std::alloc::Layout::from_size_align_unchecked(layout.alloc_size as usize, layout.alloc_align as usize) };
    let base = unsafe { std::alloc::alloc(alloc_layout) };
    if base.is_null() {
        std::alloc::handle_alloc_error(alloc_layout);
    }
    let header_ptr = unsafe { base.add(layout.header_offset as usize) };
    unsafe {
        header_ptr.sub(std::mem::size_of::<usize>()).cast::<&'static ObjectLayout>().write(layout);
        header_ptr.cast::<ObjectHeader>().write(ObjectHeader { strong: Cell::new(1), weak: Cell::new(1) });
        NonNull::new_unchecked(header_ptr.cast::<ObjectHeader>())
    }
}

#[inline(always)]
unsafe fn layout_of(header: NonNull<ObjectHeader>) -> &'static ObjectLayout {
    unsafe { *header.as_ptr().cast::<u8>().wrapping_sub(std::mem::size_of::<usize>()).cast::<&'static ObjectLayout>() }
}

#[cold]
#[inline(never)]
unsafe fn dealloc_object_raw(header: NonNull<ObjectHeader>, layout: &'static ObjectLayout) {
    let base = header.as_ptr().cast::<u8>().wrapping_sub(layout.header_offset as usize);
    let alloc_layout =
        unsafe { std::alloc::Layout::from_size_align_unchecked(layout.alloc_size as usize, layout.alloc_align as usize) };
    unsafe { std::alloc::dealloc(base, alloc_layout) };
}

#[cold]
#[inline(never)]
unsafe fn ferro_ref_drop_slow(header: NonNull<ObjectHeader>) {
    let layout = unsafe { layout_of(header) };
    let obj_ptr = unsafe { header.as_ptr().cast::<u8>().add(OBJECT_OFFSET) };
    unsafe { (layout.drop_in_place)(obj_ptr) };
    // Release the implicit weak reference held by all strong references.
    let weak = unsafe { header.as_ref().weak.get() } - 1;
    unsafe { header.as_ref().weak.set(weak) };
    if weak == 0 {
        unsafe { dealloc_object_raw(header, layout) };
    }
}

#[cold]
#[inline(never)]
unsafe fn ferro_weak_drop_slow(header: NonNull<ObjectHeader>) {
    let layout = unsafe { layout_of(header) };
    unsafe { dealloc_object_raw(header, layout) };
}

#[inline(always)]
pub(crate) unsafe fn inc_strong(header: NonNull<ObjectHeader>) {
    let strong = unsafe { header.as_ref().strong.get() };
    let next = strong.wrapping_add(1);
    if next == 0 {
        std::process::abort();
    }
    unsafe { header.as_ref().strong.set(next) };
}

#[inline(always)]
pub(crate) unsafe fn inc_weak(header: NonNull<ObjectHeader>) {
    let weak = unsafe { header.as_ref().weak.get() };
    if weak != usize::MAX {
        let next = weak.wrapping_add(1);
        if next == usize::MAX {
            std::process::abort();
        }
        unsafe { header.as_ref().weak.set(next) };
    }
}

/// A strong reference to an object of class `T` or a class derived from it.
///
/// Cloning the handle shares the object. Equality and hashing are by object
/// identity.
#[repr(transparent)]
pub struct Ref<T: ObjectType> {
    ptr: NonNull<ObjectHeader>,
    _marker: PhantomData<T>,
}

impl<T: ObjectType> Ref<T> {
    #[inline(always)]
    pub(crate) fn into_erased(self) -> NonNull<ObjectHeader> {
        std::mem::ManuallyDrop::new(self).ptr
    }

    /// The addresses the whole object lies at, whatever its class is.
    #[doc(hidden)]
    #[inline]
    pub fn memory(&self) -> std::ops::Range<usize> {
        let at = unsafe { self.ptr.as_ptr().cast::<u8>().add(OBJECT_OFFSET) } as usize;
        let size = unsafe { layout_of(self.ptr) }.object_size as usize;
        at..at + size
    }

    /// Re-tags an erased handle known to point to an instance of `T` (or a subclass).
    ///
    /// # Safety
    /// `ptr` must point to a live `ObjectHeader` whose runtime class is `T` or derives from `T`,
    /// transferring one strong reference count.
    #[inline(always)]
    pub(crate) unsafe fn from_erased_unchecked(ptr: NonNull<ObjectHeader>) -> Self {
        Ref { ptr, _marker: PhantomData }
    }

    /// Creates a new strong handle from an intrusive header pointer, incrementing strong count.
    ///
    /// # Safety
    /// `ptr` must point to a live `ObjectHeader` whose runtime class is `T` or derives from `T`.
    #[inline(always)]
    pub(crate) unsafe fn from_header_inc(ptr: NonNull<ObjectHeader>) -> Self {
        unsafe { inc_strong(ptr) };
        Ref { ptr, _marker: PhantomData }
    }

    /// The handle as one of class `U`.
    ///
    /// # Safety
    /// The object is a `U`.
    #[doc(hidden)]
    #[inline(always)]
    pub unsafe fn cast_unchecked<U: ObjectType>(self) -> Ref<U> {
        Ref { ptr: std::mem::ManuallyDrop::new(self).ptr, _marker: PhantomData }
    }

    /// Converts the handle to a handle of a base class.
    #[inline]
    pub fn upcast<U: ObjectType>(self) -> Ref<U>
    where
        T: Upcast<U>,
    {
        Ref { ptr: std::mem::ManuallyDrop::new(self).ptr, _marker: PhantomData }
    }

    /// Borrows the handle as a handle of a base class, without a copy of the
    /// handle (the borrowing form of [`upcast`](Self::upcast)).
    #[inline]
    pub fn upcast_ref<U: ObjectType>(&self) -> &Ref<U>
    where
        T: Upcast<U>,
    {
        // SAFETY: `Ref` is `repr(transparent)` over `NonNull<ObjectHeader>`; the
        // marker is zero-sized, so `Ref<T>` and `Ref<U>` have the same layout
        // and the same valid values, and `T: Upcast<U>` makes the object a `U`,
        // which is exactly what `upcast` asserts for an owned handle.
        unsafe { &*(self as *const Ref<T> as *const Ref<U>) }
    }

    /// Returns a handle of class `U` if the object is a `U`.
    #[inline]
    pub fn cast<U: ObjectType>(&self) -> Option<Ref<U>> {
        if self.is::<U>() {
            Some(unsafe { Ref::from_header_inc(self.ptr) })
        } else {
            None
        }
    }

    /// Converts the handle to class `U` if the object is a `U`, otherwise
    /// returns the handle unchanged.
    #[inline]
    pub fn downcast<U: ObjectType>(self) -> Result<Ref<U>, Self> {
        if self.is::<U>() {
            Ok(Ref { ptr: std::mem::ManuallyDrop::new(self).ptr, _marker: PhantomData })
        } else {
            Err(self)
        }
    }

    /// Borrows the existing handle as class `U` if its runtime type derives from `U`.
    #[inline]
    pub fn cast_ref<U: ObjectType>(&self) -> Option<&Ref<U>> {
        if self.is::<U>() {
            // SAFETY: Ref is transparent over `NonNull<ObjectHeader>` for every marker type.
            // The dynamic class check establishes the target invariant for this borrow.
            Some(unsafe { &*(self as *const Ref<T> as *const Ref<U>) })
        } else {
            None
        }
    }

    /// Whether the object is of class `U` or a class derived from it.
    #[inline]
    pub fn is<U: ObjectType>(&self) -> bool {
        let object: &FerroObject = (**self).upcast();
        object.get_type().is::<U>()
    }

    /// Creates a weak reference to the object.
    #[inline]
    pub fn downgrade(&self) -> WeakRef<T> {
        unsafe { WeakRef::from_header_inc(self.ptr) }
    }

    /// Whether two handles refer to the same object.
    #[inline]
    pub fn ptr_eq<U: ObjectType>(&self, other: &Ref<U>) -> bool {
        self.ptr == other.ptr
    }

    /// Whether the object has more than `known` strong handles: for a binding that asks whether
    /// anybody beside it keeps an object.
    #[doc(hidden)]
    pub fn has_more_handles_than(&self, known: usize) -> bool {
        unsafe { self.ptr.as_ref().strong.get() > known }
    }

    /// The number of handles to the object, the number of weak handles to it and its address:
    /// what a leak test says of an object that survived its scenario. For tests only.
    #[cfg(feature = "testing")]
    #[doc(hidden)]
    pub fn reference_counts(&self) -> (usize, usize, usize) {
        let strong = unsafe { self.ptr.as_ref().strong.get() };
        let weak = unsafe { self.ptr.as_ref().weak.get() };
        let explicit_weak = if strong > 0 { weak - 1 } else { weak };
        let addr = unsafe { self.ptr.as_ptr().cast::<u8>().add(OBJECT_OFFSET) } as usize;
        (strong, explicit_weak, addr)
    }
}

impl<T: ObjectType> Drop for Ref<T> {
    #[inline]
    fn drop(&mut self) {
        let strong = unsafe { self.ptr.as_ref().strong.get() };
        let next = strong - 1;
        unsafe { self.ptr.as_ref().strong.set(next) };
        if next == 0 {
            unsafe { ferro_ref_drop_slow(self.ptr) };
        }
    }
}

impl<T: ObjectType> Deref for Ref<T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        // SAFETY: a `Ref<T>` is only created by `instantiate` (for the exact
        // class), by `upcast` (statically an ancestor) and by `cast` /
        // `downcast` / `FerroObject::to_ref` (after a runtime type check), so
        // the allocation holds an object whose class is `T` or derives from
        // it, and `ObjectType` guarantees `T` is at offset zero of the payload
        // (`OBJECT_OFFSET` bytes after `ObjectHeader`).
        unsafe { &*(self.ptr.as_ptr().cast::<u8>().add(OBJECT_OFFSET) as *const T) }
    }
}

impl<T: ObjectType> Clone for Ref<T> {
    #[inline]
    fn clone(&self) -> Self {
        unsafe { Self::from_header_inc(self.ptr) }
    }
}

impl<T: ObjectType, U: ObjectType> PartialEq<Ref<U>> for Ref<T> {
    #[inline]
    fn eq(&self, other: &Ref<U>) -> bool {
        self.ptr_eq(other)
    }
}

impl<T: ObjectType> Eq for Ref<T> {}

impl<T: ObjectType> Hash for Ref<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (self.ptr.as_ptr() as usize).hash(state)
    }
}

impl<T: ObjectType> fmt::Debug for Ref<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let object: &FerroObject = (**self).upcast();
        fmt::Debug::fmt(object, f)
    }
}

/// The word that follows the pointer of every [`WeakRef`] in a build with the
/// feature `tagged-weak-references`: a reader of the memory of the process
/// (the allocation trace of the tests of the ControlCatalog) tells a weak
/// reference to an object from a strong one by it.
#[cfg(feature = "tagged-weak-references")]
pub const WEAK_REFERENCE_TAG: usize = 0x5745_414B_5245_4631_u64 as usize;

/// A weak reference to an object of class `T` or a class derived from it.
#[cfg_attr(feature = "tagged-weak-references", repr(C))]
#[cfg_attr(not(feature = "tagged-weak-references"), repr(transparent))]
pub struct WeakRef<T: ObjectType> {
    ptr: NonNull<ObjectHeader>,
    #[cfg(feature = "tagged-weak-references")]
    tag: usize,
    _marker: PhantomData<T>,
}

impl<T: ObjectType> WeakRef<T> {
    #[inline]
    fn of(ptr: NonNull<ObjectHeader>) -> Self {
        WeakRef {
            ptr,
            #[cfg(feature = "tagged-weak-references")]
            tag: WEAK_REFERENCE_TAG,
            _marker: PhantomData,
        }
    }

    #[inline(always)]
    pub(crate) fn into_erased(self) -> NonNull<ObjectHeader> {
        std::mem::ManuallyDrop::new(self).ptr
    }

    /// # Safety
    /// `ptr` must point to an `ObjectHeader` whose class is `T` or derives from `T`,
    /// transferring one weak reference count.
    #[inline(always)]
    pub(crate) unsafe fn from_erased_unchecked(ptr: NonNull<ObjectHeader>) -> Self {
        Self::of(ptr)
    }

    #[inline(always)]
    pub(crate) unsafe fn from_header_inc(ptr: NonNull<ObjectHeader>) -> Self {
        unsafe { inc_weak(ptr) };
        Self::of(ptr)
    }
}

impl<T: ObjectType> WeakRef<T> {
    /// Returns a strong reference if the object is still alive.
    #[inline]
    pub fn upgrade(&self) -> Option<Ref<T>> {
        let strong = unsafe { self.ptr.as_ref().strong.get() };
        if strong == 0 {
            None
        } else {
            Some(unsafe { Ref::from_header_inc(self.ptr) })
        }
    }

    /// Borrows the referenced object for a leaf read without incrementing the strong count.
    ///
    /// # Safety
    /// `f` must not run arbitrary code that could drop the last strong reference to the object.
    #[inline(always)]
    pub(crate) unsafe fn with_live<R>(&self, f: impl FnOnce(&T) -> R) -> Option<R> {
        if unsafe { self.ptr.as_ref().strong.get() } > 0 {
            // SAFETY: strong_count > 0 on this single thread guarantees the object is alive,
            // and `ObjectType` guarantees `T` is at offset zero of the payload.
            Some(f(unsafe { &*(self.ptr.as_ptr().cast::<u8>().add(OBJECT_OFFSET) as *const T) }))
        } else {
            None
        }
    }

    /// Converts the handle to a handle of a base class.
    #[inline]
    pub fn upcast<U: ObjectType>(self) -> WeakRef<U>
    where
        T: Upcast<U>,
    {
        WeakRef::of(std::mem::ManuallyDrop::new(self).ptr)
    }

    /// Whether the object is still there.
    #[inline]
    pub(crate) fn is_alive(&self) -> bool {
        unsafe { self.ptr.as_ref().strong.get() > 0 }
    }

    /// Whether the weak reference points at `object`.
    #[inline]
    pub fn points_to<U: ObjectType>(&self, object: &Ref<U>) -> bool {
        self.ptr == object.ptr
    }

    /// Whether the weak reference points at `object` (which, being borrowed, is alive).
    #[inline]
    pub(crate) fn points_at(&self, object: &T) -> bool {
        std::ptr::addr_eq(unsafe { self.ptr.as_ptr().cast::<u8>().add(OBJECT_OFFSET) }, object as *const T)
    }

    /// As [`points_at`](Self::points_at) for an object that is known by a base class of it.
    #[cfg(feature = "language-binding")]
    #[inline]
    pub(crate) fn points_at_base(&self, object: &crate::FerroObject) -> bool {
        std::ptr::addr_eq(unsafe { self.ptr.as_ptr().cast::<u8>().add(OBJECT_OFFSET) }, std::ptr::from_ref(object))
    }

    /// Whether two weak references point at the same object, alive or not.
    #[inline]
    pub fn ptr_eq<U: ObjectType>(&self, other: &WeakRef<U>) -> bool {
        self.ptr == other.ptr
    }
}

impl<T: ObjectType> Drop for WeakRef<T> {
    #[inline]
    fn drop(&mut self) {
        let weak = unsafe { self.ptr.as_ref().weak.get() };
        if weak != usize::MAX {
            let next = weak - 1;
            unsafe { self.ptr.as_ref().weak.set(next) };
            if next == 0 {
                unsafe { ferro_weak_drop_slow(self.ptr) };
            }
        }
    }
}

impl<T: ObjectType> Clone for WeakRef<T> {
    #[inline]
    fn clone(&self) -> Self {
        unsafe { Self::from_header_inc(self.ptr) }
    }
}

/// An optional object reference accepted by setters, convertible from a
/// handle (or a borrowed handle) of any derived class and from `None`.
pub struct Nullable<T: ObjectType>(pub Option<Ref<T>>);

impl<T: ObjectType + Upcast<U>, U: ObjectType> From<Ref<T>> for Nullable<U> {
    #[inline]
    fn from(value: Ref<T>) -> Self {
        Nullable(Some(value.upcast()))
    }
}

impl<T: ObjectType + Upcast<U>, U: ObjectType> From<&Ref<T>> for Nullable<U> {
    #[inline]
    fn from(value: &Ref<T>) -> Self {
        Nullable(Some(value.clone().upcast()))
    }
}

impl<U: ObjectType> From<Option<Ref<U>>> for Nullable<U> {
    #[inline]
    fn from(value: Option<Ref<U>>) -> Self {
        Nullable(value)
    }
}

/// A non-optional object reference accepted by methods, convertible from a
/// handle (or a borrowed handle) of any derived class.
pub trait IntoRef<U: ObjectType> {
    fn into_ref(self) -> Ref<U>;
}

impl<T: ObjectType + Upcast<U>, U: ObjectType> IntoRef<U> for Ref<T> {
    #[inline]
    fn into_ref(self) -> Ref<U> {
        self.upcast()
    }
}

impl<T: ObjectType + Upcast<U>, U: ObjectType> IntoRef<U> for &Ref<T> {
    #[inline]
    fn into_ref(self) -> Ref<U> {
        self.clone().upcast()
    }
}

/// Moves a constructed class value to the heap, attaches the virtual table of
/// its class and runs the `constructed` virtual member. The class (and its
/// base classes) are initialised first if this is the first instance on the
/// thread; see [`ObjectType::register_class`].
///
/// `value` is made on the stack and copied from there. The macro of the same name, `instantiate!(Self::construct())`, makes it where the
/// object stays, for a class whose `construct` has the attribute [`constructor`].
pub fn instantiate<T: ObjectType>(value: T) -> Ref<T> {
    instantiate_with(|| value)
}

/// Makes the object of a class where it stays, with what [`instantiate`](fn@instantiate) does for it. An element is about a kilobyte, which is not
/// copied from the stack then.
#[inline]
pub fn instantiate_with<T: ObjectType>(construct: impl FnOnce() -> T) -> Ref<T> {
    // SAFETY: the closure writes a value of the class.
    unsafe { instantiate_in(|place: *mut T| place.write(construct())) }
}

/// Makes the object of a class whose constructor writes its fields to where they stay (`construct_in` of [`constructor`]), with what
/// [`instantiate`](fn@instantiate) does for it.
///
/// # Safety
/// `construct_in` writes a value of the class to the place it is given.
#[doc(hidden)]
pub unsafe fn instantiate_in<T: ObjectType>(construct_in: impl FnOnce(*mut T)) -> Ref<T> {
    // A language binding finds an object right after its counts (`language_binding::TreePlaces`).
    #[cfg(feature = "language-binding")]
    const { assert!(std::mem::align_of::<T>() <= crate::language_binding::COUNTS) };
    T::register_class();
    let header = unsafe { alloc_object_raw(const { &ObjectLayout::of::<T>() }) };
    let place = unsafe { header.as_ptr().cast::<u8>().add(OBJECT_OFFSET).cast::<T>() };
    construct_in(place);
    let result: Ref<T> = Ref { ptr: header, _marker: PhantomData };
    let object: &FerroObject = (*result).upcast();
    let table: *const T::VTable = T::vtable();
    // SAFETY: `T::VTable` starts with the root class's table (`ObjectType`
    // invariant), and the object's most-derived class is `T`.
    unsafe { object.attach_meta(T::TYPE, table as *const ()) };
    object.constructed();
    result
}

/// Names the members of a class that give what is in one cell of the object, and nothing else: `ferro_cells!(ScrollViewer { extent, viewport })`,
/// with `state: ScrollViewerState { is_expanded }` after it for those whose cell is in a box of the object. The field has the name of the
/// member. A binding of another language reads them where they are (`language_binding::CellPlace`), which is nothing without the feature
/// `language-binding` of the crate. It does not compile where a member gives another type than its cell has.
///
/// Whoever changes such a member so that it does more than read the cell takes its name out.
#[macro_export]
macro_rules! ferro_cells {
    ($class:ident { $($member:ident),* $(,)? } $($boxed:ident : $inner:ident { $($within:ident),+ $(,)? })?) => {
        #[cfg(feature = "language-binding")]
        impl $class {
            /// Where the objects of the class have what its members give.
            #[doc(hidden)]
            pub const CELLS: &'static [$crate::language_binding::CellPlace] = &[
                $($crate::language_binding::CellPlace { member: stringify!($member), place: ::std::mem::offset_of!($class, $member) as u32, inner: 0 },)*
                $($($crate::language_binding::CellPlace {
                    member: stringify!($within),
                    place: ::std::mem::offset_of!($class, $boxed) as u32,
                    inner: ::std::mem::offset_of!($inner, $within) as u32,
                },)+)?
            ];
        }

        #[cfg(feature = "language-binding")]
        const _: () = {
            $($crate::language_binding::gives_its_cell::<$class, _>(<$class>::$member, |object| &object.$member);)*
            $($($crate::language_binding::gives_its_cell::<$class, _>(<$class>::$within, |object| &object.$boxed.$within);)+
            $crate::language_binding::is_in_a_box::<$class, $inner>(|object| &object.$boxed);)?
        };
    };
}

/// Declares a class.
///
/// ```ignore
/// #[repr(C)]
/// pub struct Decorator { base: Control, /* fields */ }
///
/// // A class without new virtual members:
/// ferro_class!(Decorator: Control);
///
/// // A class that introduces virtual members:
/// ferro_class! {
///     Layoutable: Visual, virtuals LayoutableImpl: VisualImpl {
///         /// Measures the control.
///         fn measure_override(this, available_size: Size) -> Size;
///         fn arrange_override(this, final_size: Size) -> Size;
///     }
/// }
/// ```
///
/// Both forms generate `Deref<Target = Base>`, [`Upcast`] to every ancestor,
/// the `TYPE` runtime type and [`ObjectType`], including the static
/// initialisation of the class ([`ObjectType::register_class`]). What the
/// initialisation does is taken from the other declarations of the class,
/// each optional and found by the macro without being named here:
///
/// * `ferro_properties! { impl Decorator { .. } }`, the property definitions;
/// * `fn static_constructor()`, an inherent function declared in the same
///   module ([`ClassDefaults::static_constructor`]);
/// * `ferro_class_info!(Decorator { new: Decorator::new, interfaces: [..] })`,
///   the default constructor and the interface handles the class converts
///   to.
///
/// The second form also generates:
///
/// * `LayoutableVTable`, the table of the new members;
/// * `trait LayoutableImpl`, with one associated function per member taking
///   `this: &Self`. Every class deriving from `Layoutable` implements it
///   (`impl LayoutableImpl for Border {}`) and overrides what it needs
///   ([`ferro_impl_classes!`] and [`ferro_overrides!`] write the same
///   implementation and state what it overrides, which shortens the calls);
/// * `LayoutableImplExt::parent_<member>`, to call the base implementation
///   from an override;
/// * `Layoutable::<member>(&self, ..)`, which performs the virtual call.
///
/// The declaring class must implement every member itself; these are the
/// base implementations.
///
/// A member that describes the implementation of another member is
/// declared as following it:
///
/// ```ignore
/// fn measure_hold_override(this, constraint: Size) -> Option<MeasureHold>,
///     follows measure_override else Layoutable::holds_nothing;
/// ```
///
/// Such a member is inherited only together with the member it follows. An
/// implementation that states what it overrides, and overrides neither of
/// the two, takes the slot of its base class; one that overrides the
/// followed member alone gets the function named after `else`, which is
/// also the default of the member in the `Impl` trait, so an implementation
/// written as a plain `impl` (which states nothing) never inherits it
/// either. The function takes what the member takes, with a reference to
/// the declaring class first.
#[macro_export]
macro_rules! ferro_class {
    // The default of a member in the `Impl` trait: the call of the base
    // class, or of the fallback of a member that follows another.
    (@member_default [] [$($parent:tt)*] [$($arguments:tt)*]) => { $($parent)* };
    (@member_default [$fallback:path] [$($parent:tt)*] [$($arguments:tt)*]) => { $fallback($($arguments)*) };

    // The slot of a member in the table of an implementation: the slot of
    // the base class where the implementation states it does not override
    // the member (`$forwards`), else its own function. A member that follows
    // another takes the slot of the base class only where the followed
    // member is not overridden either (`$with`), and the fallback otherwise.
    (@member_slot [] $forwards:expr, $parent:expr, $own:expr) => {
        if $forwards { $parent } else { $own }
    };
    (@member_slot [$with:expr, $fallback:path] $forwards:expr, $parent:expr, $own:expr) => {
        if $forwards {
            if $with { $parent } else { $fallback }
        } else {
            $own
        }
    };

    // What the type declares, in the order of a static initialisation:
    // interface casts, properties (field initialisers), static constructor.
    // Inherent items of the type win over the `ClassDefaults` fallbacks.
    (@class_members $name:ident) => {{
        #[allow(unused_imports)]
        use $crate::ClassDefaults as _;
        if let ::std::option::Option::Some(register) = <$name>::__REGISTER_INTERFACES {
            $crate::data::core::ValueTypes::register_deferred(register);
        }
        <$name>::__register_properties();
        <$name>::static_constructor();
    }};

    (@register_class $name:ident : $base:ident) => {
        #[inline]
        fn register_class() {
            $crate::ferro_thread_local! {
                static REGISTERED: ::std::cell::Cell<bool> = const { ::std::cell::Cell::new(false) };
            }
            #[cold]
            #[inline(never)]
            fn init() {
                <$base as $crate::ObjectType>::register_class();
                $crate::__register_class::<$name>();
                $crate::ferro_class!(@class_members $name);
            }
            if !REGISTERED.get() {
                ::core::hint::cold_path();
                // Set first: the initialisation may create instances of the
                // class or call its property accessors.
                REGISTERED.set(true);
                init();
            }
        }
    };

    (@common $name:ident : $base:ident) => {
        const _: () = assert!(
            ::std::mem::offset_of!($name, base) == 0,
            "class structs must be #[repr(C)] with `base` as their first field"
        );

        impl ::std::ops::Deref for $name {
            type Target = $base;
            #[inline]
            fn deref(&self) -> &$base {
                &self.base
            }
        }

        impl<T: ?Sized> $crate::Upcast<T> for $name
        where
            $base: $crate::Upcast<T>,
        {
            #[inline]
            fn upcast(&self) -> &T {
                $crate::Upcast::upcast(&self.base)
            }
        }

        impl $crate::Upcast<$name> for $name {
            #[inline]
            fn upcast(&self) -> &$name {
                self
            }
        }

        impl $crate::StaticType for $name {
            const TYPE: &'static $crate::TypeInfo = {
                static TYPE: $crate::TypeInfo = $crate::TypeInfo::new(
                    stringify!($name),
                    Some(<$base as $crate::StaticType>::TYPE),
                )
                .with_identity(<$name>::__IDENTITY)
                .with_kind(<$name as $crate::ObjectType>::KIND)
                .with_module_path(::std::module_path!())
                .with_class_init(<$name as $crate::ObjectType>::register_class)
                .with_table_size(::std::mem::size_of::<<$name as $crate::ObjectType>::VTable>())
                .with_constructor({
                    #[allow(unused_imports)]
                    use $crate::ClassDefaults as _;
                    <$name>::__CONSTRUCTOR
                })
                .with_first_use_properties({
                    #[allow(unused_imports)]
                    use $crate::ClassDefaults as _;
                    <$name>::__FIRST_USE_PROPERTIES
                })
                .with_const_handles([
                    ::std::any::TypeId::of::<$crate::Ref<$name>>(),
                    ::std::any::TypeId::of::<::std::option::Option<$crate::Ref<$name>>>(),
                ])
                .with_handle_registration($crate::data::core::ValueTypes::register_object::<$name>)
                .with_interfaces({
                    #[allow(unused_imports)]
                    use $crate::ClassDefaults as _;
                    <$name>::__INTERFACES
                })
                .with_markup({
                    #[allow(unused_imports)]
                    use $crate::ClassDefaults as _;
                    <$name>::__MARKUP
                })
                .with_change_handler_layer($crate::__change_handler_layer::<$name>())
                .with_change_handler::<$name>();
                &TYPE
            };
        }

        impl $name {
            /// The runtime type of this class.
            // Generated for every class: a class the crate that declares it never names by its
            // runtime type would warn in that crate.
            #[allow(dead_code)]
            pub const TYPE: &'static $crate::TypeInfo = <$name as $crate::StaticType>::TYPE;

            /// The identity of this class, which type checks compare (#612).
            #[doc(hidden)]
            pub const __IDENTITY: &'static $crate::TypeIdentity = {
                static IDENTITY: $crate::TypeIdentity = $crate::TypeIdentity::new(stringify!($name));
                &IDENTITY
            };

            /// Returns a strong reference to this object.
            // Generated for every class, like `TYPE`: not every class takes a reference to itself.
            #[allow(dead_code)]
            #[inline]
            pub fn to_ref(&self) -> $crate::Ref<$name> {
                $crate::FerroObject::ref_of(self)
            }
        }
    };

    ($name:ident : $base:ident) => {
        $crate::ferro_class!(@common $name: $base);

        // SAFETY: the offset assertion above proves the layout requirement;
        // the table type is the parent's.
        unsafe impl $crate::ObjectType for $name {
            type Parent = $base;
            type VTable = <$base as $crate::ObjectType>::VTable;

            const CLASS_VTABLE: Self::VTable = {
                // First the table of the parent, and with it those above: the slots below take their
                // functions from it, and the compiler has it by then. Asked for from within the slots,
                // each class would add the whole chain above it to the depth of the compiler's queries.
                let _ = <$base as $crate::ObjectType>::CLASS_VTABLE;
                <$name as $crate::Subclassable<$name>>::VTABLE
            };
            const IDENTITY: &'static $crate::TypeIdentity = <$name>::__IDENTITY;
            const KIND: u16 = {
                #[allow(unused_imports)]
                use $crate::ClassDefaults as _;
                <$name>::__KIND
            };

            #[inline]
            fn vtable() -> &'static Self::VTable {
                if const { !<$name as $crate::Subclassable<$name>>::OVERRIDES_ANY } {
                    <$base as $crate::ObjectType>::vtable()
                } else {
                    static VTABLE: <$base as $crate::ObjectType>::VTable = <$name as $crate::ObjectType>::CLASS_VTABLE;
                    &VTABLE
                }
            }

            $crate::ferro_class!(@register_class $name: $base);
        }

        impl<T> $crate::Subclassable<T> for $name
        where
            $base: $crate::Subclassable<T>,
        {
            const VTABLE: Self::VTable = <$base as $crate::Subclassable<T>>::VTABLE;
            const OVERRIDES_ANY: bool = <$base as $crate::Subclassable<T>>::OVERRIDES_ANY;
        }
    };

    (
        $name:ident : $base:ident, virtuals $impl_trait:ident : $parent_impl:path {
            $(
                $(#[$meta:meta])*
                fn $method:ident(this $(, $arg:ident : $arg_ty:ty)* $(,)?) $(-> $ret:ty)?
                    $(, follows $followed:ident else $fallback:path)?;
            )*
        }
    ) => {
        $crate::ferro_class!(@common $name: $base);

        $crate::__paste! {
            /// The virtual table of the class.
            #[derive(Clone, Copy)]
            #[repr(C)]
            pub struct [<$name VTable>] {
                pub base: <$base as $crate::ObjectType>::VTable,
                $(pub $method: fn(&$name $(, $arg_ty)*) $(-> $ret)?,)*
            }

            // SAFETY: the offset assertion above proves the layout
            // requirement; the table is `#[repr(C)]` and starts with the
            // parent's table.
            unsafe impl $crate::ObjectType for $name {
                type Parent = $base;
                type VTable = [<$name VTable>];

                const CLASS_VTABLE: Self::VTable = {
                    // First the table of the parent, and with it those above: the slots below take their
                    // functions from it, and the compiler has it by then. Asked for from within the slots,
                    // each class would add the whole chain above it to the depth of the compiler's queries.
                    let _ = <$base as $crate::ObjectType>::CLASS_VTABLE;
                    <$name as $crate::Subclassable<$name>>::VTABLE
                };
                const IDENTITY: &'static $crate::TypeIdentity = <$name>::__IDENTITY;
                const KIND: u16 = {
                    #[allow(unused_imports)]
                    use $crate::ClassDefaults as _;
                    <$name>::__KIND
                };

                #[inline]
                fn vtable() -> &'static Self::VTable {
                    static VTABLE: [<$name VTable>] = <$name as $crate::ObjectType>::CLASS_VTABLE;
                    &VTABLE
                }

                $crate::ferro_class!(@register_class $name: $base);
            }

            /// The overridable members introduced by the class.
            pub trait $impl_trait: $parent_impl + $crate::Upcast<$name> {
                /// The names of the members this implementation overrides,
                /// where it states them: `None` for an implementation
                /// written as a plain `impl`. Set by `ferro_impl_classes!`
                /// and `ferro_overrides!`, never by hand: the table of the
                /// class is built from it.
                #[doc(hidden)]
                const __OVERRIDES: ::std::option::Option<&'static [&'static str]> = ::std::option::Option::None;

                $(
                    $(#[$meta])*
                    #[allow(unused_variables)]
                    fn $method(this: &Self $(, $arg: $arg_ty)*) $(-> $ret)? {
                        $crate::ferro_class!(@member_default
                            [$($fallback)?]
                            [<Self as [<$impl_trait Ext>]>::[<parent_ $method>](this $(, $arg)*)]
                            [$crate::Upcast::<$name>::upcast(this) $(, $arg)*]
                        )
                    }
                )*
            }

            /// Access to the base implementations of the overridable members.
            pub trait [<$impl_trait Ext>]: $impl_trait {
                $(
                    /// Calls the base class implementation of the member.
                    #[inline]
                    fn [<parent_ $method>](this: &Self $(, $arg: $arg_ty)*) $(-> $ret)? {
                        let table = $crate::parent_vtable::<Self, [<$name VTable>]>();
                        (table.$method)($crate::Upcast::<$name>::upcast(this) $(, $arg)*)
                    }
                )*
            }

            impl<T: $impl_trait> [<$impl_trait Ext>] for T {}

            impl<T: $impl_trait> $crate::Subclassable<T> for $name
            where
                $base: $crate::Subclassable<T>,
            {
                const VTABLE: [<$name VTable>] = [<$name VTable>] {
                    base: <$base as $crate::Subclassable<T>>::VTABLE,
                    $(
                        // A member `T` states it does not override is the
                        // default, which calls this slot of the parent
                        // table: the slot itself is taken.
                        $method: $crate::ferro_class!(@member_slot
                            [$(
                                $crate::__forwards_to_parent::<T, [<$name VTable>]>(
                                    <T as $impl_trait>::__OVERRIDES,
                                    ::std::stringify!($followed),
                                ),
                                $fallback
                            )?]
                            $crate::__forwards_to_parent::<T, [<$name VTable>]>(
                                <T as $impl_trait>::__OVERRIDES,
                                ::std::stringify!($method),
                            ),
                            // SAFETY: the parent of `T` is `$name` or derives
                            // from it (`__forwards_to_parent` checked it), so
                            // its table starts with this one.
                            unsafe { $crate::__parent_vtable_part::<T, [<$name VTable>]>() }.$method,
                            // SAFETY: this table is only attached to objects
                            // whose most-derived class is `T`.
                            |this $(, $arg)*| T::$method(unsafe { $crate::cast_this::<$name, T>(this) } $(, $arg)*)
                        ),
                    )*
                };
                const OVERRIDES_ANY: bool = <$base as $crate::Subclassable<T>>::OVERRIDES_ANY
                    || match <T as $impl_trait>::__OVERRIDES {
                        ::std::option::Option::Some(overrides) => !overrides.is_empty(),
                        ::std::option::Option::None => true,
                    };
            }

            impl $name {
                $(
                    $(#[$meta])*
                    #[inline]
                    pub fn $method(&self $(, $arg: $arg_ty)*) $(-> $ret)? {
                        $crate::perf_count_virtual!(concat!(stringify!($name), "::", stringify!($method)));
                        let table = $crate::FerroObject::vtable_of::<$name>(self);
                        (table.$method)(self $(, $arg)*)
                    }
                )*
            }
        }
    };

    (
        $name:ident : $base:ident, virtuals $impl_trait:ident : $parent_impl:path {
            $(
                $(#[$meta:meta])*
                fn $method:ident(this $(, $arg:ident : $arg_ty:ty)* $(,)?) $(-> $ret:ty)?
                    $(, follows $followed:ident else $fallback:path)?;
            )*
            cold {
                $(
                    $(#[$cold_meta:meta])*
                    fn $cold_method:ident(this $(, $cold_arg:ident : $cold_arg_ty:ty)* $(,)?) $(-> $cold_ret:ty)?
                        $(, follows $cold_followed:ident else $cold_fallback:path)?;
                )*
            }
        }
    ) => {
        $crate::ferro_class!(@common $name: $base);

        $crate::__paste! {
            /// Out-of-line cold virtual table shared by subclasses that override none of these
            /// rarely overridden members.
            #[derive(Clone, Copy)]
            #[repr(C)]
            pub struct [<$name ColdVTable>] {
                $(pub $cold_method: fn(&$name $(, $cold_arg_ty)*) $(-> $cold_ret)?,)*
            }

            /// The virtual table of the class.
            #[derive(Clone, Copy)]
            #[repr(C)]
            pub struct [<$name VTable>] {
                pub base: <$base as $crate::ObjectType>::VTable,
                $(pub $method: fn(&$name $(, $arg_ty)*) $(-> $ret)?,)*
                pub cold: &'static [<$name ColdVTable>],
            }

            // SAFETY: the offset assertion above proves the layout
            // requirement; the table is `#[repr(C)]` and starts with the
            // parent's table.
            unsafe impl $crate::ObjectType for $name {
                type Parent = $base;
                type VTable = [<$name VTable>];

                const CLASS_VTABLE: Self::VTable = {
                    let _ = <$base as $crate::ObjectType>::CLASS_VTABLE;
                    <$name as $crate::Subclassable<$name>>::VTABLE
                };
                const IDENTITY: &'static $crate::TypeIdentity = <$name>::__IDENTITY;
                const KIND: u16 = {
                    #[allow(unused_imports)]
                    use $crate::ClassDefaults as _;
                    <$name>::__KIND
                };

                #[inline]
                fn vtable() -> &'static Self::VTable {
                    static VTABLE: [<$name VTable>] = <$name as $crate::ObjectType>::CLASS_VTABLE;
                    &VTABLE
                }

                $crate::ferro_class!(@register_class $name: $base);
            }

            /// The overridable members introduced by the class.
            pub trait $impl_trait: $parent_impl + $crate::Upcast<$name> {
                #[doc(hidden)]
                const __OVERRIDES: ::std::option::Option<&'static [&'static str]> = ::std::option::Option::None;

                $(
                    $(#[$meta])*
                    #[allow(unused_variables)]
                    fn $method(this: &Self $(, $arg: $arg_ty)*) $(-> $ret)? {
                        $crate::ferro_class!(@member_default
                            [$($fallback)?]
                            [<Self as [<$impl_trait Ext>]>::[<parent_ $method>](this $(, $arg)*)]
                            [$crate::Upcast::<$name>::upcast(this) $(, $arg)*]
                        )
                    }
                )*

                $(
                    $(#[$cold_meta])*
                    #[allow(unused_variables)]
                    fn $cold_method(this: &Self $(, $cold_arg: $cold_arg_ty)*) $(-> $cold_ret)? {
                        $crate::ferro_class!(@member_default
                            [$($cold_fallback)?]
                            [<Self as [<$impl_trait Ext>]>::[<parent_ $cold_method>](this $(, $cold_arg)*)]
                            [$crate::Upcast::<$name>::upcast(this) $(, $cold_arg)*]
                        )
                    }
                )*
            }

            /// Access to the base implementations of the overridable members.
            pub trait [<$impl_trait Ext>]: $impl_trait {
                $(
                    /// Calls the base class implementation of the member.
                    #[inline]
                    fn [<parent_ $method>](this: &Self $(, $arg: $arg_ty)*) $(-> $ret)? {
                        let table = $crate::parent_vtable::<Self, [<$name VTable>]>();
                        (table.$method)($crate::Upcast::<$name>::upcast(this) $(, $arg)*)
                    }
                )*

                $(
                    /// Calls the base class implementation of the member.
                    #[inline]
                    fn [<parent_ $cold_method>](this: &Self $(, $cold_arg: $cold_arg_ty)*) $(-> $cold_ret)? {
                        let table = $crate::parent_vtable::<Self, [<$name VTable>]>();
                        (table.cold.$cold_method)($crate::Upcast::<$name>::upcast(this) $(, $cold_arg)*)
                    }
                )*
            }

            impl<T: $impl_trait> [<$impl_trait Ext>] for T {}

            impl<T: $impl_trait> $crate::Subclassable<T> for $name
            where
                $base: $crate::Subclassable<T>,
            {
                const VTABLE: [<$name VTable>] = [<$name VTable>] {
                    base: <$base as $crate::Subclassable<T>>::VTABLE,
                    $(
                        $method: $crate::ferro_class!(@member_slot
                            [$(
                                $crate::__forwards_to_parent::<T, [<$name VTable>]>(
                                    <T as $impl_trait>::__OVERRIDES,
                                    ::std::stringify!($followed),
                                ),
                                $fallback
                            )?]
                            $crate::__forwards_to_parent::<T, [<$name VTable>]>(
                                <T as $impl_trait>::__OVERRIDES,
                                ::std::stringify!($method),
                            ),
                            unsafe { $crate::__parent_vtable_part::<T, [<$name VTable>]>() }.$method,
                            |this $(, $arg)*| T::$method(unsafe { $crate::cast_this::<$name, T>(this) } $(, $arg)*)
                        ),
                    )*
                    cold: if $crate::__forwards_cold_group::<T, [<$name VTable>]>(
                        <T as $impl_trait>::__OVERRIDES,
                        &[$(::std::stringify!($cold_method), $(::std::stringify!($cold_followed),)?)*],
                    ) {
                        // SAFETY: `__forwards_cold_group` verified `T::Parent::VTable` begins with
                        // `[<$name VTable>]`, and `T` overrides none of the cold members.
                        unsafe { $crate::__parent_vtable_part::<T, [<$name VTable>]>() }.cold
                    } else {
                        &[<$name ColdVTable>] {
                            $(
                                $cold_method: $crate::ferro_class!(@member_slot
                                    [$(
                                        $crate::__forwards_to_parent::<T, [<$name VTable>]>(
                                            <T as $impl_trait>::__OVERRIDES,
                                            ::std::stringify!($cold_followed),
                                        ),
                                        $cold_fallback
                                    )?]
                                    $crate::__forwards_to_parent::<T, [<$name VTable>]>(
                                        <T as $impl_trait>::__OVERRIDES,
                                        ::std::stringify!($cold_method),
                                    ),
                                    unsafe { $crate::__parent_vtable_part::<T, [<$name VTable>]>() }.cold.$cold_method,
                                    |this $(, $cold_arg)*| T::$cold_method(unsafe { $crate::cast_this::<$name, T>(this) } $(, $cold_arg)*)
                                ),
                            )*
                        }
                    },
                };
                const OVERRIDES_ANY: bool = <$base as $crate::Subclassable<T>>::OVERRIDES_ANY
                    || match <T as $impl_trait>::__OVERRIDES {
                        ::std::option::Option::Some(overrides) => !overrides.is_empty(),
                        ::std::option::Option::None => true,
                    };
            }

            impl $name {
                $(
                    $(#[$meta])*
                    #[inline]
                    pub fn $method(&self $(, $arg: $arg_ty)*) $(-> $ret)? {
                        $crate::perf_count_virtual!(concat!(stringify!($name), "::", stringify!($method)));
                        let table = $crate::FerroObject::vtable_of::<$name>(self);
                        (table.$method)(self $(, $arg)*)
                    }
                )*

                $(
                    $(#[$cold_meta])*
                    #[inline]
                    pub fn $cold_method(&self $(, $cold_arg: $cold_arg_ty)*) $(-> $cold_ret)? {
                        $crate::perf_count_virtual!(concat!(stringify!($name), "::", stringify!($cold_method)));
                        let table = $crate::FerroObject::vtable_of::<$name>(self);
                        (table.cold.$cold_method)(self $(, $cold_arg)*)
                    }
                )*
            }
        }
    };
}

/// Declares the facts about a class that untyped code (markup, untyped
/// bindings) needs and cannot derive: its default constructor, the
/// interface handles its handle converts to and its markup metadata. Every
/// part is optional; the parts may be written in any order.
///
/// ```ignore
/// ferro_class!(SolidColorBrush: Brush);
/// ferro_class_info!(SolidColorBrush {
///     new: SolidColorBrush::new,
///     interfaces: [Rc<dyn IBrush>],
/// });
///
/// ferro_class!(Panel: Control);
/// ferro_class_info!(Panel {
///     new: Panel::new,
///     markup: {
///         content: Children,
///         properties: [
///             Children: Rc<Controls> { get: Panel::children },
///         ],
///     },
/// });
/// ```
///
/// * `new` is a function without parameters that returns the handle of a new
///   instance. It implements [`DefaultConstructible`] for the class, the
///   static path to the constructor, and becomes
///   [`TypeInfo::default_constructor`] with the tables of types (the feature
///   `full-reflection`; see [`TypeInfo::with_constructor`]).
/// * `interfaces` lists the handle types `I` that `Ref<Class>` converts to
///   with `Into<I>`, or, as `I => function`, with the given
///   `fn(Ref<Class>) -> I` (for an interface of another crate, for which
///   the conversion trait cannot be implemented). They are registered with the untyped value conversions
///   when the class is initialised, for the class and every class deriving
///   from it (a more derived class that lists the same interface takes
///   precedence for its own instances), and are listed by
///   [`TypeInfo::interfaces`].
/// * `markup` states what markup needs beyond the registered properties of
///   the class, which need no declaration: the content property, plain
///   (non-registered) properties and collections, constructors with
///   arguments, methods, static values, events and attributes. The parts are
///   the ones of [`ferro_markup_type!`](crate::ferro_markup_type) (without
///   `handles`, `this` and `base`, which follow from the class); instance
///   members are called with `&Ref<Class>`, so `Class::method` paths work as
///   callables. It becomes [`TypeInfo::markup`]: constant data that costs
///   nothing until it is read.
#[macro_export]
macro_rules! ferro_class_info {
    (@new $name:ident $constructor:expr) => {
        impl $name {
            #[doc(hidden)]
            pub const __CONSTRUCTOR: ::std::option::Option<fn() -> $crate::Ref<$crate::FerroObject>> =
                ::std::option::Option::Some(|| $crate::Ref::<$name>::upcast($constructor()));
        }

        impl $crate::DefaultConstructible for $name {
            #[inline]
            fn new_instance() -> $crate::Ref<$name> {
                $constructor()
            }
        }
    };

    (@cast) => {
        |object| ::std::convert::Into::into(object)
    };

    (@cast $cast:expr) => {
        $cast
    };

    (@interfaces $name:ident [$($interface:ty $(=> $cast:expr)?),* $(,)?]) => {
        impl $name {
            #[doc(hidden)]
            pub const __INTERFACES: &'static [$crate::metadata::TypeOf] =
                &[$($crate::data::core::ValueType::of::<$interface>),*];

            #[doc(hidden)]
            #[cold]
            #[optimize(size)]
            pub fn __register_interfaces() {
                $(
                    $crate::data::core::ValueTypes::register_interface::<$name, $interface>(
                        $crate::ferro_class_info!(@cast $($cast)?),
                    );
                )*
            }

            #[doc(hidden)]
            pub const __REGISTER_INTERFACES: ::std::option::Option<fn()> = ::std::option::Option::Some(<$name>::__register_interfaces);
        }
    };

    (@markup $name:ident { $($body:tt)* }) => {
        impl $name {
            $crate::__ferro_markup_functions!($crate::__ferro_markup_fns!($crate::Ref<$name>, $crate::Ref<$name>; $($body)*););

            #[doc(hidden)]
            pub const __MARKUP: ::std::option::Option<&'static $crate::metadata::MarkupType> = {
                static MARKUP: $crate::metadata::MarkupType = {
                    #[allow(unused_mut)]
                    let mut markup = $crate::metadata::MarkupType::new(
                        ::std::stringify!($name),
                        $crate::metadata::MarkupTypeKind::Class,
                        ::std::module_path!(),
                    );
                    markup.handles = &[
                        $crate::data::core::ValueType::of::<$crate::Ref<$name>>,
                        $crate::data::core::ValueType::of::<::std::option::Option<$crate::Ref<$name>>>,
                    ];
                    markup.type_info = ::std::option::Option::Some(|| <$name as $crate::StaticType>::TYPE);
                    markup.interfaces = {
                        #[allow(unused_imports)]
                        use $crate::ClassDefaults as _;
                        <$name>::__INTERFACES
                    };
                    $crate::__ferro_compiler_metadata!(
                        markup.this = ::std::option::Option::Some($crate::data::core::ValueType::of::<$crate::Ref<$name>>);
                        markup.value = ::std::option::Option::Some($crate::data::core::ValueType::of::<$crate::Ref<$name>>);
                    );
                    // A class handle is no shared handle: its properties have no typed path hook.
                    $crate::__ferro_markup_items!(markup, $crate::Ref<$name>, untyped; $($body)*);
                    markup
                };
                ::std::option::Option::Some(&MARKUP)
            };
        }
    };

    (@parts $name:ident;) => {};

    (@parts $name:ident; new: $constructor:expr $(, $($rest:tt)*)?) => {
        $crate::ferro_class_info!(@new $name $constructor);
        $crate::ferro_class_info!(@parts $name; $($($rest)*)?);
    };

    (@parts $name:ident; interfaces: $interfaces:tt $(, $($rest:tt)*)?) => {
        $crate::ferro_class_info!(@interfaces $name $interfaces);
        $crate::ferro_class_info!(@parts $name; $($($rest)*)?);
    };

    (@parts $name:ident; markup: $markup:tt $(, $($rest:tt)*)?) => {
        $crate::ferro_class_info!(@markup $name $markup);
        $crate::ferro_class_info!(@parts $name; $($($rest)*)?);
    };

    ($name:ident { $($parts:tt)* }) => {
        $crate::ferro_class_info!(@parts $name; $($parts)*);
    };
}

/// Declares the runtime type of a type that is not a class: a type that
/// owns attached properties and cannot be instantiated as an object.
///
/// ```ignore
/// pub struct KeyboardNavigation;
/// ferro_static_type!(KeyboardNavigation);
///
/// ferro_properties! {
///     impl KeyboardNavigation {
///         pub fn tab_index_property() -> AttachedProperty<i32> { .. }
///     }
/// }
/// ```
///
/// Unlike a hand-written `impl StaticType`, the runtime type carries the
/// static initialisation of the type (its `ferro_properties!` block and its
/// `fn static_constructor()`, as for a class), so its properties are found
/// by owner type and name before any accessor was called, and it knows its
/// module, hence its namespace.
#[macro_export]
macro_rules! ferro_static_type {
    ($name:ident) => {
        impl $crate::StaticType for $name {
            const TYPE: &'static $crate::TypeInfo = {
                #[cold]
                fn class_init() {
                    $crate::ferro_thread_local! {
                        static REGISTERED: ::std::cell::Cell<bool> = const { ::std::cell::Cell::new(false) };
                    }
                    if !REGISTERED.replace(true) {
                        $crate::TypeInfo::register(<$name as $crate::StaticType>::TYPE);
                        $crate::ferro_class!(@class_members $name);
                    }
                }
                static TYPE: $crate::TypeInfo = $crate::TypeInfo::new(stringify!($name), None)
                    .with_module_path(::std::module_path!())
                    .with_class_init(class_init)
                    .with_first_use_properties({
                        #[allow(unused_imports)]
                        use $crate::ClassDefaults as _;
                        <$name>::__FIRST_USE_PROPERTIES
                    });
                &TYPE
            };
        }

        impl $name {
            /// The runtime type of this type.
            #[allow(dead_code)]
            pub const TYPE: &'static $crate::TypeInfo = <$name as $crate::StaticType>::TYPE;
        }
    };
}

/// Chooses how objects are made: with the feature `language-binding`, whose applications make their elements one by one, where they stay
/// (the first block), and without it as before (the second one). For the expansions of [`constructor`] and [`instantiate!`] alone.
#[cfg(feature = "language-binding")]
#[doc(hidden)]
#[macro_export]
macro_rules! __ferro_in_place {
    ({ $($there:tt)* } { $($copied:tt)* }) => { $($there)* };
}

#[cfg(not(feature = "language-binding"))]
#[doc(hidden)]
#[macro_export]
macro_rules! __ferro_in_place {
    ({ $($there:tt)* } { $($copied:tt)* }) => { $($copied)* };
}

/// Writes `construct` of a class, with the attribute [`constructor`], from the values of its fields.
#[doc(hidden)]
#[macro_export]
macro_rules! ferro_construct {
    ($(#[$($inline:tt)*])? $class:ident { $($fields:tt)* }) => {
        /// Creates the class data; see `FerroObject::construct`.
        #[$crate::constructor]
        $(#[$($inline)*])?
        pub fn construct() -> $class {
            $class { $($fields)* }
        }
    };
}

/// Implements class `Impl` traits with no overrides.
///
/// ```ignore
/// ferro_impl_classes!(Border: FerroObjectImpl, StyledElementImpl, VisualImpl);
/// ```
///
/// Unlike `impl VisualImpl for Border {}`, which means the same, this form
/// states that nothing is overridden, and the table of the class is built
/// from that: every slot of the members of these traits is the slot of the
/// base class, so a call reaches the implementation without passing through
/// a forwarding function of this class.
#[macro_export]
macro_rules! ferro_impl_classes {
    ($name:ty : $($trait_:path),+ $(,)?) => {
        $(
            impl $trait_ for $name {
                const __OVERRIDES: ::std::option::Option<&'static [&'static str]> = ::std::option::Option::Some(&[]);
            }
        )+
    };
}

/// Implements a class `Impl` trait and states which of its members the
/// implementation overrides: the ones written in the block.
///
/// ```ignore
/// ferro_overrides! { impl FerroObjectImpl for Border {
///     fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
///         Self::parent_on_property_changed(this, change);
///         // ..
///     }
/// } }
/// ```
///
/// The implementation is the one a plain `impl FerroObjectImpl for Border`
/// with the same functions gives. What the macro adds is the list of their
/// names, from which the table of the class is built: the slot of a member
/// that is not in the block is the slot of the base class, so a call of it
/// reaches the implementation without passing through a forwarding function
/// of this class. The list is taken from the functions themselves and cannot
/// differ from them.
///
/// The block holds functions only, each with its attributes and
/// documentation, as the members of an `Impl` trait are. Before them, the block of a
/// `FerroObjectImpl` may state what its change handlers react to among inherited values
/// (`inherited_reactions: <InheritedReactions>;`, see
/// [`InheritedReactions`](crate::InheritedReactions)), and to what they react among all properties, for a language binding only
/// (`binding_reactions: |property| <InheritedReaction>;`).
#[macro_export]
macro_rules! ferro_overrides {
    (@reactions) => {};
    (@reactions [$reactions:expr]) => {
        const __INHERITED_REACTIONS: ::std::option::Option<$crate::InheritedReactions> = ::std::option::Option::Some($reactions);
    };
    (@reactions $([$reactions:expr])? {$for_binding:expr}) => {
        const __INHERITED_REACTIONS: ::std::option::Option<$crate::InheritedReactions> =
            $crate::InheritedReactions::for_binding($for_binding, $crate::ferro_overrides!(@stated $($reactions)?));
    };
    (@stated) => { ::std::option::Option::None };
    (@stated $reactions:expr) => { ::std::option::Option::Some($reactions) };
    (
        impl $trait_:ident for $name:ident {
            $(inherited_reactions: $reactions:expr;)?
            $(binding_reactions: $for_binding:expr;)?
            $(
                $(#[$meta:meta])*
                fn $method:ident ( $($params:tt)* ) $(-> $ret:ty)? $body:block
            )*
        }
    ) => {
        impl $trait_ for $name {
            const __OVERRIDES: ::std::option::Option<&'static [&'static str]> =
                ::std::option::Option::Some(&[$(::std::stringify!($method)),*]);
            $crate::ferro_overrides! { @reactions $([$reactions])? $({$for_binding})? }

            $(
                $(#[$meta])*
                fn $method($($params)*) $(-> $ret)? $body
            )*
        }
    };
}

#[cfg(test)]
#[path = "type_identity_tests.rs"]
mod type_identity_tests;
