use crate::data::{BindingBase, BindingError, BindingExpressionBase, BindingPriority, BindingValue, BindingValueType};
use crate::direct_property;
use crate::ferro_property::value_equals;
use crate::property_store::{BindingSource, DirectBindingObserver, Followed, LocalValueBindingObserver, TemplateShape, ValueStore};
use crate::reactive::{Disposable, IDisposable, IObservable};
use crate::threading::Dispatcher;
use crate::type_system::{__forwards_to_parent, cast_this, parent_vtable};
use crate::utilities::{HandlerList, OptionCell, RareCell};
use crate::styled_property::StoredProperty;
use crate::{
    AnyValue, BoxedValue, DirectPropertyBase, FerroProperty, FerroPropertyChangedEventArgs,
    Nullable, ObjectType, PropertyValue, Ref, StaticType, StyledProperty, Subclassable, TypeIdentity, TypeInfo, Upcast, WeakRef,
};
use std::any::{Any, TypeId};
use std::cell::{Cell, OnceCell, RefCell};
use std::fmt;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use smallvec::SmallVec;

#[cfg(test)]
#[path = "tests/current_value_restore_tests.rs"]
mod current_value_restore_tests;

/// The object-owned data slots of an object (`FerroObject::instance_data`), kept in the part of
/// its value store that is allocated on first use, so an object without data pays nothing.
/// A few slots at most (one per library that keeps data on an object), so a list searched in
/// order: no map, and no instance of the generic code of a map in every application.
pub(crate) type InstanceDataMap = Vec<(TypeId, Rc<dyn Any>)>;

type PropertyChangedHandler = dyn Fn(&FerroPropertyChangedEventArgs<'_>);
type SuppressedLocalValueHandler = dyn Fn(&FerroObject, &'static FerroProperty);

const WILDCARD_PROPERTY_ID: u32 = u32::MAX;
static NEXT_PROPERTY_CHANGED_TOKEN: AtomicU64 = AtomicU64::new(1);

#[cfg(test)]
crate::ferro_thread_local! {
    static LISTENERS_ASKED: Cell<u32> = const { Cell::new(0) };
}

/// How often this thread asked a listener of an object whether it hears a property.
#[cfg(test)]
pub(crate) fn listeners_asked() -> u32 {
    LISTENERS_ASKED.with(Cell::get)
}

/// Who hears changes of the properties of an object.
#[derive(Clone)]
enum Hearer {
    /// A handler, for one property or for all ([`WILDCARD_PROPERTY_ID`]).
    One(u32, Rc<PropertyChangedHandler>),
    /// An object made by the template of this one: so many items of the list say which properties it follows.
    Templated(u32, WeakRef<FerroObject>, Rc<TemplateShape>),
    /// The rows of [`FerroObject::follow_unset`], or the properties of [`FerroObject::follow_own`].
    Rows(Weak<Followed>),
    /// What listens to one property, and lives elsewhere.
    Listener(u32, Weak<dyn PropertyListener>),
}

/// What hears the changes of a property without a handler of its own: a binding is one block of memory then.
pub(crate) trait PropertyListener {
    fn told(&self, e: &FerroPropertyChangedEventArgs<'_>);
}

impl Hearer {
    /// Whether it hears a change of a property.
    #[inline]
    fn hears(&self, property_id: u32) -> bool {
        #[cfg(test)]
        LISTENERS_ASKED.with(|asked| asked.set(asked.get() + 1));
        match self {
            Self::One(id, _) => *id == property_id || *id == WILDCARD_PROPERTY_ID,
            Self::Templated(count, _, shape) => shape.is_followed(*count as usize, property_id),
            Self::Rows(rows) => rows.upgrade().is_some_and(|rows| rows.sources().contains(&property_id)),
            Self::Listener(id, _) => *id == property_id,
        }
    }

    fn hears_all(&self) -> bool {
        matches!(self, Self::One(WILDCARD_PROPERTY_ID, _))
    }

    /// Calls `each` with the property of each of its subscriptions, in their order.
    fn for_each_property(&self, mut each: impl FnMut(u32)) {
        match self {
            Self::One(id, _) | Self::Listener(id, _) => each(*id),
            Self::Templated(count, _, shape) => shape.for_each(*count as usize, |item| item.source.iter().for_each(|source| each(source.id()))),
            Self::Rows(rows) => rows.upgrade().iter().for_each(|rows| rows.sources().iter().for_each(|source| each(*source))),
        }
    }

    /// Tells it a change of a property where it hears it: once for each subscription to it.
    #[inline]
    fn tell(&self, property_id: u32, e: &FerroPropertyChangedEventArgs<'_>) {
        #[cfg(test)]
        LISTENERS_ASKED.with(|asked| asked.set(asked.get() + 1));
        match self {
            Self::One(id, handler) if *id == property_id || *id == WILDCARD_PROPERTY_ID => handler(e),
            Self::Listener(id, listener) if *id == property_id => {
                if let Some(listener) = listener.upgrade() {
                    listener.told(e);
                }
            }
            Self::Templated(count, object, shape) => {
                for _ in 0..shape.times_followed(*count as usize, property_id) {
                    // What one of them runs may be the end of it.
                    let Some(object) = object.upgrade() else { return };
                    object.values().templated_parent_tells(&object, e.property());
                }
            }
            Self::Rows(rows) => {
                let times = rows.upgrade().map_or(0, |rows| rows.sources().iter().filter(|source| **source == property_id).count());
                for _ in 0..times {
                    let Some(rows) = rows.upgrade() else { return };
                    rows.source_changed(e.property());
                }
            }
            Self::One(..) | Self::Listener(..) => {}
        }
    }
}

struct PropertyChangedListenerState {
    /// Each with the token of its first subscription. Those of the others follow it, and those of the next entry come after them.
    entries: SmallVec<[(u64, Hearer); 2]>,
    /// The bits of the properties somebody hears, and all of them where somebody hears every property. A property without
    /// its bit is heard by nobody; one with its bit may be: some properties have a bit in common.
    heard: u64,
}

impl PropertyChangedListenerState {
    #[inline]
    fn bits_of(property_id: u32) -> u64 {
        if property_id == WILDCARD_PROPERTY_ID { u64::MAX } else { 1 << (property_id & 63) }
    }

    /// The place of the first entry that hears a property.
    #[inline]
    fn first_that_hears(&self, property_id: u32) -> Option<usize> {
        if self.heard & Self::bits_of(property_id) == 0 {
            return None;
        }
        self.entries.iter().position(|(_, hearer)| hearer.hears(property_id))
    }

    /// Somebody left. Many leave one after the other, so the bits are made again each time half of the entries did, not
    /// for each of them; until then a bit that nobody has is one look at the entries for nothing.
    fn entries_left(&mut self, heard_all: bool) {
        if heard_all || self.entries.len().is_power_of_two() {
            let mut heard = 0;
            self.entries.iter().for_each(|(_, hearer)| hearer.for_each_property(|id| heard |= Self::bits_of(id)));
            self.heard = heard;
        }
    }
}

/// One-pointer-wide property-changed listener store supporting both wildcard listeners and
/// single-property listeners (e.g. `TemplateBindingExpression`), preserving exact registration
/// order while avoiding O(P · T) closure dispatch and preserving `hears_inherited` pruning.
/// What follows several properties has one entry for all of them, which counts as one listener
/// for each (docs/porting/desktop-performance.md, section 9.119).
struct PropertyChangedListeners {
    state: Cell<Option<Rc<PropertyChangedListenerState>>>,
}

impl PropertyChangedListeners {
    const fn new() -> Self {
        Self { state: Cell::new(None) }
    }

    #[inline]
    fn with<R>(&self, f: impl FnOnce(&mut Option<Rc<PropertyChangedListenerState>>) -> R) -> R {
        let mut state = self.state.take();
        let result = f(&mut state);
        self.state.set(state);
        result
    }

    fn make_mut(state: &mut Rc<PropertyChangedListenerState>) -> &mut PropertyChangedListenerState {
        if Rc::get_mut(state).is_none() {
            let copy = PropertyChangedListenerState { entries: state.entries.clone(), heard: state.heard };
            *state = Rc::new(copy);
        }
        Rc::get_mut(state).expect("uniquely owned after copy")
    }

    /// Adds somebody with `count` subscriptions. The token of the first; those of the others follow it.
    fn add(&self, hearer: Hearer, count: u32) -> u64 {
        let token = NEXT_PROPERTY_CHANGED_TOKEN.fetch_add(u64::from(count), Ordering::Relaxed);
        self.with(|state| {
            let state = state.get_or_insert_with(|| {
                Rc::new(PropertyChangedListenerState { entries: SmallVec::new(), heard: 0 })
            });
            let inner = Self::make_mut(state);
            hearer.for_each_property(|id| inner.heard |= PropertyChangedListenerState::bits_of(id));
            inner.entries.push((token, hearer));
        });
        token
    }

    /// Has somebody else hear what the entry with `token` did, which has one subscription, at its place.
    fn replace(&self, token: u64, hearer: Hearer) {
        // The old one is dropped when the list is in its cell again.
        let _old = self.with(|state| {
            let state = state.as_mut()?;
            let index = state.entries.binary_search_by_key(&token, |(t, _)| *t).ok()?;
            Some(std::mem::replace(&mut Self::make_mut(state).entries[index].1, hearer))
        });
    }

    /// Has each subscription of the entry that begins with `token` have an entry of its own, to be given to somebody
    /// ([`replace`](Self::replace)).
    fn split(&self, token: u64) {
        let _old = self.with(|state| {
            let state = state.as_mut()?;
            let index = state.entries.binary_search_by_key(&token, |(t, _)| *t).ok()?;
            let entries = &mut Self::make_mut(state).entries;
            let (_, hearer) = entries.remove(index);
            let nobody: Rc<PropertyChangedHandler> = Rc::new(|_| {});
            let mut own: SmallVec<[(u64, Hearer); 8]> = SmallVec::new();
            hearer.for_each_property(|id| own.push((token + own.len() as u64, Hearer::One(id, nobody.clone()))));
            entries.insert_many(index, own);
            Some(hearer)
        });
    }

    /// Removes the subscriptions with `count` tokens from `first` on.
    fn remove_all(&self, first: u64, count: u32) {
        let _removed: SmallVec<[(u64, Hearer); 1]> = self.with(|state| {
            let Some(rc) = state.as_mut() else { return SmallVec::new() };
            let begin = rc.entries.partition_point(|(token, _)| *token < first);
            let end = rc.entries.partition_point(|(token, _)| *token < first + u64::from(count));
            if begin == end {
                return SmallVec::new();
            }
            let inner = Self::make_mut(rc);
            let removed: SmallVec<[(u64, Hearer); 1]> = inner.entries.drain(begin..end).collect();
            inner.entries_left(removed.iter().any(|(_, hearer)| hearer.hears_all()));
            if inner.entries.is_empty() {
                *state = None;
            }
            removed
        });
    }

    fn remove(&self, token: u64) -> bool {
        let removed: Option<Hearer> = self.with(|state| {
            let rc = state.as_mut()?;
            let index = rc.entries.binary_search_by_key(&token, |(t, _)| *t).ok()?;
            let inner = Self::make_mut(rc);
            let (_, hearer) = inner.entries.remove(index);
            inner.entries_left(hearer.hears_all());
            if inner.entries.is_empty() {
                *state = None;
            }
            Some(hearer)
        });
        removed.is_some()
    }

    #[inline]
    fn len(&self) -> usize {
        self.with(|state| {
            let mut count = 0;
            state.iter().flat_map(|state| &state.entries).for_each(|(_, hearer)| hearer.for_each_property(|_| count += 1));
            count
        })
    }

    /// Asked for each object a value is inherited to, of which most have no listener.
    #[inline(always)]
    fn hears_property(&self, property_id: u32) -> bool {
        // SAFETY: only read here, and nothing is run that could reach this cell: whether somebody hears a property is a comparison of numbers.
        match unsafe { &*self.state.as_ptr() } {
            None => false,
            Some(state) => state.first_that_hears(property_id).is_some(),
        }
    }

    /// Whether somebody may hear a property, asked with each change: `false` for an object without a listener, and for nearly all properties that the
    /// listeners of the object do not hear.
    #[inline(always)]
    fn may_hear(&self, property_id: u32) -> bool {
        // SAFETY: as in `hears_property`.
        unsafe { &*self.state.as_ptr() }.as_ref().is_some_and(|state| (state.heard >> (property_id & 63)) & 1 != 0)
    }

    /// Those who hear a property now, and the place of the first of them.
    #[inline]
    fn snapshot_for(&self, property_id: u32) -> Option<(Rc<PropertyChangedListenerState>, usize)> {
        // SAFETY: as in `hears_property`; what is given is another reference to the list, not a borrow of it.
        let state = unsafe { &*self.state.as_ptr() }.as_ref()?;
        let first = state.first_that_hears(property_id)?;
        Some((state.clone(), first))
    }
}

#[derive(Default)]
struct SuppressedLocalValueHandlers(HandlerList<SuppressedLocalValueHandler>);

type SuppressedLocalValueHooks = (fn(&FerroObject) -> bool, fn(&FerroObject, &'static FerroProperty));

crate::ferro_thread_local! {
    /// The check and the notification of watchers of suppressed local writes, installed by the
    /// first watcher (`FerroObject::suppressed_local_value_changed`): until then a coerced write
    /// reads no instance data for them.
    static SUPPRESSED_LOCAL_VALUES: Cell<Option<SuppressedLocalValueHooks>> = const { Cell::new(None) };
}

/// The virtual table of [`FerroObject`].
#[derive(Clone, Copy)]
#[repr(C)]
pub struct FerroObjectVTable {
    pub constructed: fn(&FerroObject),
    pub on_property_changed_core: fn(&FerroObject, &FerroPropertyChangedEventArgs<'_>),
    pub on_property_changed: fn(&FerroObject, &FerroPropertyChangedEventArgs<'_>),
    pub update_data_validation: fn(&FerroObject, &'static FerroProperty, BindingValueType, Option<&BindingError>),
}

/// Sentinel vtable installed by `FerroObject::construct()` until `instantiate_in` attaches
/// the most-derived class's vtable. Using a non-null vtable eliminates all null checks and
/// `FerroObject::vt::fault` blocks at every virtual call site in the binary.
#[cold]
#[inline(never)]
fn uninstantiated_fault(_this: &FerroObject) {
    panic!("object is not instantiated");
}

static UNINSTANTIATED_VTABLE: FerroObjectVTable = FerroObjectVTable {
    constructed: uninstantiated_fault,
    on_property_changed_core: base_on_property_changed_core,
    on_property_changed: base_on_property_changed,
    update_data_validation: base_update_data_validation,
};

/// The inheritance children of an object, in the order they were added.
type InheritanceChildren = RefCell<std::collections::VecDeque<WeakRef<FerroObject>>>;

/// The bytes a development build adds to every object: the record of local writes that hot reload
/// keeps in a debug build (`local_write_versions` of the value store, with
/// `cfg(all(debug_assertions, feature = "hot-reload"))`), and 0 in the build that ships. The size
/// tests of the object and of the element classes take it off, so that they hold the sizes of the
/// build that ships in every build, the test run of the whole workspace included (where
/// `ferroui-hot-reload` turns the feature on).
#[doc(hidden)]
pub const DEVELOPMENT_OBJECT_BYTES: usize = if cfg!(all(debug_assertions, feature = "hot-reload")) {
    std::mem::size_of::<RefCell<Vec<(u32, u64, u64)>>>()
} else {
    0
};

/// An object with [`FerroProperty`] support: the root of the class hierarchy.
#[repr(C)]
pub struct FerroObject {
    vtable: Cell<&'static FerroObjectVTable>,
    type_info: Cell<&'static TypeInfo>,
    values: ValueStore,
    // Not upstream (docs/porting/desktop-performance.md, section 9.67): read by upgrading and
    // written whole, so a cell without a borrow flag.
    inheritance_parent: OptionCell<WeakRef<FerroObject>>,
    /// The inheritance children, in the order they were added. A deque searched from both ends:
    /// a panel unlinks its children from the first or from the last, and each is found at once
    /// and removed without moving the others (FerroUI deviation, desktop-performance.md section
    /// 9.21: removing every child of a parent was quadratic in their number).
    ///
    /// Made with the first child (FerroUI deviation, section 9.107): the leaves of a tree, a
    /// large part of its elements, never have one, and the list in the object was 40 bytes.
    inheritance_children: RareCell<InheritanceChildren>,
    property_changed: PropertyChangedListeners,
    /// The dispatcher of the thread that owns this object; resolved the first
    /// time it is asked for, so that constructing an object costs nothing.
    dispatcher: OnceCell<Arc<Dispatcher>>,
}

// Every element of every application is as large as this: a field more is paid by all of them. (Of the build that ships: a
// development build adds `DEVELOPMENT_OBJECT_BYTES`, the tracing of leak tests a word to each weak reference.)
#[cfg(all(target_pointer_width = "64", not(feature = "tagged-weak-references")))]
const _: () = assert!(std::mem::size_of::<FerroObject>() - DEVELOPMENT_OBJECT_BYTES == 184);

/// The identity of the root class, which type checks compare (#612).
static FERRO_OBJECT_IDENTITY: TypeIdentity = TypeIdentity::new("FerroObject");

static FERRO_OBJECT_TYPE: TypeInfo = TypeInfo::new("FerroObject", None)
    .with_identity(&FERRO_OBJECT_IDENTITY)
    .with_kind(<FerroObject as ObjectType>::KIND)
    // The handlers of the root class do nothing of their own with a change.
    .with_change_handler_layer(crate::type_system::ChangeHandlerLayer::Absent)
    .with_module_path(module_path!())
    .with_class_init(<FerroObject as ObjectType>::register_class)
    .with_table_size(std::mem::size_of::<FerroObjectVTable>())
    .with_const_handles([std::any::TypeId::of::<Ref<FerroObject>>(), std::any::TypeId::of::<Option<Ref<FerroObject>>>()])
    .with_interfaces({
        #[allow(unused_imports)]
        use crate::ClassDefaults as _;
        <FerroObject>::__INTERFACES
    })
    .with_markup({
        #[allow(unused_imports)]
        use crate::ClassDefaults as _;
        <FerroObject>::__MARKUP
    });

impl StaticType for FerroObject {
    const TYPE: &'static TypeInfo = &FERRO_OBJECT_TYPE;
}

impl Upcast<FerroObject> for FerroObject {
    #[inline]
    fn upcast(&self) -> &FerroObject {
        self
    }
}

// Named functions so subclasses across crates inherit the exact same function pointers
// in `FerroObjectVTable` (rather than distinct closure instantiations per crate).
fn base_on_property_changed_core(this: &FerroObject, change: &FerroPropertyChangedEventArgs<'_>) {
    <FerroObject as FerroObjectImpl>::on_property_changed_core(this, change);
}

fn base_on_property_changed(_this: &FerroObject, _change: &FerroPropertyChangedEventArgs<'_>) {}

fn base_update_data_validation(
    _this: &FerroObject,
    _property: &'static FerroProperty,
    _state: BindingValueType,
    _error: Option<&BindingError>,
) {
}

// SAFETY: the root class has no base; its table is the root table.
unsafe impl ObjectType for FerroObject {
    type Parent = FerroObject;
    type VTable = FerroObjectVTable;

    const CLASS_VTABLE: FerroObjectVTable = FerroObjectVTable {
        on_property_changed_core: base_on_property_changed_core,
        on_property_changed: base_on_property_changed,
        update_data_validation: base_update_data_validation,
        ..<FerroObject as Subclassable<FerroObject>>::VTABLE
    };

    const IDENTITY: &'static TypeIdentity = &FERRO_OBJECT_IDENTITY;
    const KIND: u16 = crate::type_kinds::FERRO_OBJECT;

    #[inline]
    fn vtable() -> &'static FerroObjectVTable {
        static VTABLE: FerroObjectVTable = <FerroObject as ObjectType>::CLASS_VTABLE;
        &VTABLE
    }

    #[inline]
    fn register_class() {
        crate::ferro_thread_local! {
            static REGISTERED: Cell<bool> = const { Cell::new(false) };
        }
        if !REGISTERED.replace(true) {
            crate::type_system::__register_class::<FerroObject>();
        }
    }
}

/// The overridable members of [`FerroObject`].
pub trait FerroObjectImpl: ObjectType {
    /// The names of the members this implementation overrides, where it
    /// states them: `None` for an implementation written as a plain `impl`.
    /// Set by [`ferro_impl_classes!`](crate::ferro_impl_classes) and
    /// [`ferro_overrides!`](crate::ferro_overrides), never by hand: the
    /// table of the class is built from it.
    #[doc(hidden)]
    const __OVERRIDES: Option<&'static [&'static str]> = None;

    /// What the change handlers of this implementation react to among inherited values, where
    /// it states it. Set by [`ferro_overrides!`](crate::ferro_overrides), never by hand.
    #[doc(hidden)]
    const __INHERITED_REACTIONS: Option<crate::InheritedReactions> = None;

    /// Called once, right after the object has been allocated. This is where
    /// constructor logic that needs a reference to the object runs. Overrides
    /// must call `parent_constructed` first.
    fn constructed(this: &Self) {
        Self::parent_constructed(this)
    }

    /// Called for every property change on the object, including changes of
    /// non-effective (base) values. Overriding this is rarely needed; override
    /// [`on_property_changed`](Self::on_property_changed) instead.
    fn on_property_changed_core(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed_core(this, change)
    }

    /// Called when the effective value of a property changes on the object.
    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change)
    }

    /// Called to update the validation state for properties for which data
    /// validation is enabled.
    fn update_data_validation(
        this: &Self,
        property: &'static FerroProperty,
        state: BindingValueType,
        error: Option<&BindingError>,
    ) {
        Self::parent_update_data_validation(this, property, state, error)
    }
}

/// Access to the base implementations of the [`FerroObjectImpl`] members.
pub trait FerroObjectImplExt: FerroObjectImpl {
    #[inline]
    fn parent_constructed(this: &Self) {
        (parent_vtable::<Self, FerroObjectVTable>().constructed)(this.upcast())
    }

    #[inline]
    fn parent_on_property_changed_core(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        (parent_vtable::<Self, FerroObjectVTable>().on_property_changed_core)(this.upcast(), change)
    }

    #[inline]
    fn parent_on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        // Where only the classes are told that react to the property, the next one of them is it.
        #[cfg(feature = "language-binding")]
        if change.next_layer(this.upcast()) {
            return;
        }
        (parent_vtable::<Self, FerroObjectVTable>().on_property_changed)(this.upcast(), change)
    }

    #[inline]
    fn parent_update_data_validation(
        this: &Self,
        property: &'static FerroProperty,
        state: BindingValueType,
        error: Option<&BindingError>,
    ) {
        (parent_vtable::<Self, FerroObjectVTable>().update_data_validation)(this.upcast(), property, state, error)
    }
}

impl<T: FerroObjectImpl> FerroObjectImplExt for T {}

impl<T: FerroObjectImpl> Subclassable<T> for FerroObject {
    // A member `T` states it does not override is the default, which calls
    // the same slot of the parent table and does nothing else: the slot itself
    // is taken, so that a call reaches the implementation without a
    // forwarding function of every class in between. A change of a property
    // goes through two of these members.
    //
    // SAFETY (all casts): the table is only attached to objects whose
    // most-derived class is `T`. SAFETY (the parent's slots): the parent of
    // `T` derives from `FerroObject` (`__forwards_to_parent` checked it), so
    // its table starts with this one.
    const VTABLE: FerroObjectVTable = FerroObjectVTable {
        constructed: if __forwards_to_parent::<T, FerroObjectVTable>(<T as FerroObjectImpl>::__OVERRIDES, "constructed") {
            unsafe { crate::type_system::__parent_vtable_part::<T, FerroObjectVTable>() }.constructed
        } else {
            |this| T::constructed(unsafe { cast_this::<FerroObject, T>(this) })
        },
        on_property_changed_core: if __forwards_to_parent::<T, FerroObjectVTable>(
            <T as FerroObjectImpl>::__OVERRIDES,
            "on_property_changed_core",
        ) {
            unsafe { crate::type_system::__parent_vtable_part::<T, FerroObjectVTable>() }.on_property_changed_core
        } else {
            |this, change| T::on_property_changed_core(unsafe { cast_this::<FerroObject, T>(this) }, change)
        },
        on_property_changed: if __forwards_to_parent::<T, FerroObjectVTable>(
            <T as FerroObjectImpl>::__OVERRIDES,
            "on_property_changed",
        ) {
            unsafe { crate::type_system::__parent_vtable_part::<T, FerroObjectVTable>() }.on_property_changed
        } else {
            |this, change| T::on_property_changed(unsafe { cast_this::<FerroObject, T>(this) }, change)
        },
        update_data_validation: if __forwards_to_parent::<T, FerroObjectVTable>(
            <T as FerroObjectImpl>::__OVERRIDES,
            "update_data_validation",
        ) {
            unsafe { crate::type_system::__parent_vtable_part::<T, FerroObjectVTable>() }.update_data_validation
        } else {
            |this, property, state, error| {
                T::update_data_validation(unsafe { cast_this::<FerroObject, T>(this) }, property, state, error)
            }
        },
    };
    const OVERRIDES_ANY: bool = match <T as FerroObjectImpl>::__OVERRIDES {
        Some(overrides) => !overrides.is_empty(),
        None => true,
    };
}


#[crate::ferro_override]
impl FerroObjectImpl for FerroObject {
    fn constructed(_this: &Self) {}

    fn on_property_changed_core(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        if change.is_effective_value_change() {
            this.on_property_changed(change);
        }
    }

    fn on_property_changed(_this: &Self, _change: &FerroPropertyChangedEventArgs<'_>) {}

    fn update_data_validation(
        _this: &Self,
        _property: &'static FerroProperty,
        _state: BindingValueType,
        _error: Option<&BindingError>,
    ) {
    }
}

impl FerroObject {
    /// The runtime type of this class.
    pub const TYPE: &'static TypeInfo = &FERRO_OBJECT_TYPE;

    /// Creates the class data. Use from the `construct` function of a derived
    /// class; the object becomes usable once passed to
    /// [`instantiate`](fn@crate::instantiate).
    pub fn construct() -> FerroObject {
        crate::ensure_platform_core_hooks();
        FerroObject {
            vtable: Cell::new(&UNINSTANTIATED_VTABLE),
            type_info: Cell::new(Self::TYPE),
            values: ValueStore::new(),
            inheritance_parent: OptionCell::new(),
            inheritance_children: RareCell::new(),
            property_changed: PropertyChangedListeners::new(),
            dispatcher: OnceCell::new(),
        }
    }

    /// Writes the class data to where an object stays ([`constructor`](macro@crate::constructor)).
    ///
    /// # Safety
    /// There is room for a value at `place`, and nobody reads it before.
    #[cfg(feature = "language-binding")]
    #[doc(hidden)]
    #[inline]
    pub unsafe fn construct_in(place: *mut Self) {
        // SAFETY: the caller's.
        unsafe { place.write(Self::construct()) }
    }

    /// Returns object-owned data of the declared slot type, without reading a
    /// property, binding, resource or user-visible Tag. Use a distinct newtype for
    /// each independent library slot. The original Rc allocation is retained.
    pub fn instance_data<T: Any>(&self) -> Option<Rc<T>> {
        self.verify_access();
        self.values
            .instance_data()?
            .with(|slots| slots?.iter().find(|(id, _)| *id == TypeId::of::<T>()).map(|(_, value)| value.clone()))?
            .downcast::<T>()
            .ok()
    }

    /// Replaces or removes one object-owned data slot and returns the old value.
    /// No property notifications are raised. The map is allocated on first write
    /// and freed when its last slot is removed. Old values are returned after the
    /// store borrow ends, so their destructors can reenter this object safely.
    ///
    /// This is explicit object ownership, not a tracing-GC ephemeron: values must
    /// not strongly retain the owner through a cycle. Use WeakRef for back-links.
    pub fn set_instance_data<T: Any>(&self, value: Option<Rc<T>>) -> Option<Rc<T>> {
        self.verify_access();
        // Removing a slot of an object that never held one allocates nothing.
        let slot = match value {
            Some(_) => self.values.instance_data_or_create(),
            None => match self.values.instance_data() {
                Some(slot) => slot,
                None => return None,
            },
        };
        // Taken and put back with no user code in between: the old value drops after this.
        let mut storage = slot.take();
        let id = TypeId::of::<T>();
        let previous = match value {
            Some(value) => {
                let slots = storage.get_or_insert_with(|| Box::new(Vec::new()));
                match slots.iter_mut().find(|(slot, _)| *slot == id) {
                    Some((_, existing)) => Some(std::mem::replace(existing, value)),
                    None => {
                        slots.push((id, value));
                        None
                    }
                }
            }
            None => {
                let previous = storage.as_mut().and_then(|slots| {
                    let index = slots.iter().position(|(slot, _)| *slot == id)?;
                    Some(slots.remove(index).1)
                });
                if storage.as_ref().is_some_and(|slots| slots.is_empty()) {
                    storage = None;
                }
                previous
            }
        };
        slot.set(storage);
        previous.and_then(|value| value.downcast::<T>().ok())
    }

    /// Whether the rare part of the value store was allocated (for the tests of the slots, which
    /// measure the build that ships: 64-bit, without tagged weak references).
    #[cfg(all(test, target_pointer_width = "64", not(feature = "tagged-weak-references")))]
    pub(crate) fn values_have_rare_part(&self) -> bool {
        self.values.instance_data().is_some()
    }

    /// Returns the [`Dispatcher`] that this object is associated with: the
    /// dispatcher of the thread that owns the object.
    #[inline]
    pub fn dispatcher(&self) -> &Arc<Dispatcher> {
        // Objects cannot leave their thread, so the dispatcher of the calling
        // thread is the dispatcher of the object.
        self.dispatcher.get_or_init(Dispatcher::current_dispatcher)
    }

    /// Returns whether the calling thread is the thread that owns this
    /// object.
    #[inline]
    pub fn check_access(&self) -> bool {
        self.dispatcher().check_access()
    }

    /// Checks that the calling thread is the thread that owns this object.
    ///
    /// # Panics
    /// Panics when it is not.
    #[inline]
    #[track_caller]
    pub fn verify_access(&self) {
        self.dispatcher().verify_access()
    }

    /// Creates a plain object.
    pub fn new() -> Ref<FerroObject> {
        crate::ensure_platform_core_hooks();
        crate::instantiate(Self::construct())
    }

    /// Attaches the runtime type and virtual table of an instantiated object.
    ///
    /// # Safety
    /// `vtable` must point to the `'static` virtual table of the most-derived
    /// class of the object that `self` is the root part of, and `self` must
    /// reside at offset `OBJECT_OFFSET` inside an `ObjectBox<T>`.
    #[doc(hidden)]
    #[inline]
    pub(crate) unsafe fn attach_meta(&self, type_info: &'static TypeInfo, vtable: *const ()) {
        self.type_info.set(type_info);
        self.vtable.set(unsafe { &*(vtable as *const FerroObjectVTable) });
    }

    /// Replaces the virtual table of an already-instantiated object.
    ///
    /// # Safety
    /// `vtable` must point to the `'static` virtual table of the most-derived class of the object.
    #[doc(hidden)]
    #[inline]
    pub unsafe fn set_vtable(&self, vtable: *const ()) {
        self.vtable.set(unsafe { &*(vtable as *const FerroObjectVTable) });
    }

    /// Replaces the runtime [`TypeInfo`] of an already-instantiated object (used by foreign C ABI classes).
    #[doc(hidden)]
    #[inline]
    pub unsafe fn set_type_info(&self, type_info: &'static TypeInfo) {
        self.type_info.set(type_info);
    }

    #[inline(always)]
    fn vt(&self) -> &'static FerroObjectVTable {
        self.vtable.get()
    }

    /// Returns the intrusive `ObjectHeader` located immediately before this instantiated object.
    #[inline]
    fn intrusive_header(&self) -> std::ptr::NonNull<crate::type_system::ObjectHeader> {
        #[cold]
        #[inline(never)]
        fn not_instantiated() -> ! {
            panic!("object is not instantiated")
        }
        if std::ptr::eq(self.vtable.get(), &UNINSTANTIATED_VTABLE) {
            not_instantiated();
        }
        let header_ptr = (self as *const FerroObject as *const u8)
            .wrapping_sub(crate::type_system::OBJECT_OFFSET)
            as *mut crate::type_system::ObjectHeader;
        // SAFETY: instantiated objects are always allocated by `instantiate_in` with `ObjectHeader`
        // at `-OBJECT_OFFSET`.
        unsafe { std::ptr::NonNull::new_unchecked(header_ptr) }
    }

    /// Returns the virtual table of the object viewed as class `T`'s table.
    #[doc(hidden)]
    #[inline(always)]
    pub fn vtable_of<T: ObjectType>(this: &T) -> &'static T::VTable {
        let object: &FerroObject = this.upcast();
        let table: *const FerroObjectVTable = object.vt();
        // SAFETY: `this` is the `T` part of a live object, so the object's
        // most-derived class derives from `T` and its table starts with
        // `T::VTable` (`ObjectType` invariant).
        unsafe { &*(table as *const T::VTable) }
    }

    /// Returns a strong reference to the object that `this` is part of.
    #[doc(hidden)]
    #[inline]
    pub fn ref_of<T: ObjectType>(this: &T) -> Ref<T> {
        #[cold]
        #[inline(never)]
        fn being_dropped() -> ! {
            panic!("object is not instantiated or is being dropped")
        }
        let object: &FerroObject = this.upcast();
        let header = object.intrusive_header();
        if unsafe { header.as_ref().strong.get() } == 0 {
            being_dropped();
        }
        unsafe { Ref::from_header_inc(header) }
    }

    /// A strong reference to this object.
    #[inline]
    pub fn to_ref(&self) -> Ref<FerroObject> {
        Self::ref_of(self)
    }

    /// A weak reference to this object.
    #[inline]
    pub fn to_weak(&self) -> WeakRef<FerroObject> {
        let header = self.intrusive_header();
        unsafe { WeakRef::from_header_inc(header) }
    }

    /// The runtime type of the object.
    #[inline(always)]
    pub fn get_type(&self) -> &'static TypeInfo {
        self.type_info.get()
    }

    /// Whether the object is of class `T` or a class derived from it.
    #[inline]
    pub fn is<T: ObjectType>(&self) -> bool {
        self.get_type().is::<T>()
    }

    /// Returns the object viewed as class `T` if it is one.
    #[inline]
    pub fn downcast_ref<T: ObjectType>(&self) -> Option<&T> {
        if self.is::<T>() {
            // SAFETY: the runtime type derives from `T`, so `self` is the root
            // part of an object that has `T` at offset zero.
            Some(unsafe { cast_this::<FerroObject, T>(self) })
        } else {
            None
        }
    }

    #[inline]
    pub(crate) fn values(&self) -> &ValueStore {
        &self.values
    }

    // --- virtual dispatch -------------------------------------------------

    #[inline]
    pub(crate) fn constructed(&self) {
        crate::perf_count_virtual!("FerroObject::constructed");
        (self.vt().constructed)(self)
    }

    #[inline]
    pub(crate) fn on_property_changed_core(&self, change: &FerroPropertyChangedEventArgs<'_>) {
        crate::perf_count_virtual!("FerroObject::on_property_changed_core");
        (self.vt().on_property_changed_core)(self, change)
    }

    /// Invokes the `on_property_changed` virtual member.
    #[inline]
    pub fn on_property_changed(&self, change: &FerroPropertyChangedEventArgs<'_>) {
        crate::perf_count_virtual!("FerroObject::on_property_changed");
        (self.vt().on_property_changed)(self, change)
    }

    #[inline]
    pub(crate) fn on_update_data_validation(
        &self,
        property: &'static FerroProperty,
        state: BindingValueType,
        error: Option<BindingError>,
    ) {
        crate::perf_count_virtual!("FerroObject::update_data_validation");
        (self.vt().update_data_validation)(self, property, state, error.as_ref())
    }

    // --- inheritance ------------------------------------------------------

    /// The parent object that inherited property values are inherited from.
    pub fn inheritance_parent(&self) -> Option<Ref<FerroObject>> {
        self.inheritance_parent.upgrade()
    }

    /// Whether `parent` is the inheritance parent of the object (`InheritanceParent == parent`),
    /// without taking a handle to it.
    pub(crate) fn is_inheritance_parent(&self, parent: &FerroObject) -> bool {
        self.inheritance_parent.with(|weak| weak.is_some_and(|weak| weak.points_at(parent)))
    }

    /// Sets the parent object that inherited property values are inherited
    /// from.
    pub fn set_inheritance_parent(&self, value: impl Into<Nullable<FerroObject>>) {
        let value = value.into().0;
        #[cfg(not(feature = "language-binding"))]
        if let Some(parent) = value.as_ref().and_then(|value| value.downcast_ref::<crate::StyledElement>()) {
            parent.passes_values_to_others();
        }
        self.inherit_from(value);
    }

    /// [`set_inheritance_parent`](Self::set_inheritance_parent) for an element that gets its logical parent.
    pub(crate) fn inherit_from(&self, value: Option<Ref<FerroObject>>) {
        let value = value.as_ref();
        let old = self.inheritance_parent();
        let same = match (&old, value) {
            (Some(a), Some(b)) => a.ptr_eq(b),
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        if let Some(old) = &old {
            old.remove_inheritance_child(self);
        }
        self.inheritance_parent.set(value.map(Ref::downgrade));
        #[cfg(feature = "language-binding")]
        crate::controls::element_answers_changed();
        // One that had no parent has nothing it knows of those above it; a tree is made of such ones. What is below it knows that there was nobody, where it is
        // the root of a tree.
        if old.is_some() || cfg!(feature = "language-binding") || self.had_inheritance_children() {
            if let Some(element) = self.downcast_ref::<crate::StyledElement>() {
                element.styling_parent_changed();
            }
        }
        if let Some(new) = value {
            let mut children = new.inheritance_children.get_or_init(Default::default).borrow_mut();
            if children.len() == children.capacity() {
                // Before growing, forget children that were dropped without
                // being detached (amortised constant time).
                children.retain(|c| c.upgrade().is_some());
            }
            children.push_back(self.to_weak());
        }
        #[cfg(feature = "language-binding")]
        let _moves = crate::language_binding::Moves::of(self, &old);
        self.values.set_inheritance_parent(self, value);
    }

    /// Whether an object inherits from this one or did.
    #[inline]
    pub(crate) fn had_inheritance_children(&self) -> bool {
        self.inheritance_children.get().is_some()
    }

    /// Whether an object inherits from this one, or did when it was dropped.
    #[inline]
    pub(crate) fn has_inheritance_children(&self) -> bool {
        self.inheritance_children.get().is_some_and(|children| !children.borrow().is_empty())
    }

    fn remove_inheritance_child(&self, child: &FerroObject) {
        let child = child.to_ref();
        // A child is in the list once at most: the first entry found from either end is it.
        let Some(children) = self.inheritance_children.get() else { return };
        let mut children = children.borrow_mut();
        let (mut front, mut back) = (0, children.len());
        while front < back {
            if children[front].points_to(&child) {
                children.remove(front);
                return;
            }
            back -= 1;
            if children[back].points_to(&child) {
                children.remove(back);
                return;
            }
            front += 1;
        }
    }

    /// Calls `f` for each inheritance child, by index over the count at the
    /// start, as the original iterates `GetInheritanceChildren()`: no copy
    /// of the children for every object a change propagates through. A child
    /// that was dropped without being detached is skipped.
    pub(crate) fn for_each_inheritance_child(&self, mut f: impl FnMut(&Ref<FerroObject>)) {
        self.all_inheritance_children(|child| {
            f(child);
            true
        });
    }

    /// Whether `f` is true for all inheritance children, asked as in [`for_each_inheritance_child`](Self::for_each_inheritance_child) up to the first it
    /// is false for.
    pub(crate) fn all_inheritance_children(&self, mut f: impl FnMut(&Ref<FerroObject>) -> bool) -> bool {
        let Some(children) = self.inheritance_children.get() else { return true };
        let count = children.borrow().len();
        for index in 0..count {
            // Deviation (DEVIATIONS.md, Property system): upstream's
            // `children[i]` throws past the end; here the list holds weak
            // references and `inheritance_children` prunes dropped children,
            // which can shorten it during the loop, so the loop stops instead.
            let child = match children.borrow().get(index) {
                Some(child) => child.upgrade(),
                None => break,
            };
            if child.is_some_and(|child| !f(&child)) {
                return false;
            }
        }
        true
    }

    /// The number of entries of the list of inheritance children, children dropped and not yet
    /// forgotten included: the length that adding and removing a child walks. For tests that
    /// check that the list stays proportional to the live children.
    #[cfg(feature = "testing")]
    #[doc(hidden)]
    pub fn inheritance_child_entries(&self) -> usize {
        self.inheritance_children.get().map_or(0, |children| children.borrow().len())
    }

    pub(crate) fn inheritance_children(&self) -> Vec<Ref<FerroObject>> {
        let Some(children) = self.inheritance_children.get() else { return Vec::new() };
        let mut children = children.borrow_mut();
        if children.is_empty() {
            return Vec::new();
        }
        let result: Vec<Ref<FerroObject>> = children.iter().filter_map(WeakRef::upgrade).collect();
        if result.len() != children.len() {
            // Forget children that were dropped without being detached: a
            // weak reference keeps the child's allocation alive.
            children.retain(|c| c.upgrade().is_some());
        }
        result
    }

    // --- styled properties ------------------------------------------------

    /// Starts tracking explicit local/current writes to this property and returns
    /// its version. Equal-value writes count; style evaluation does not.
    /// Tracking lives with this object and is available only in development builds.
    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    pub fn local_write_version(&self, property: &FerroProperty) -> u64 {
        self.values.local_write_version(property)
    }

    /// Tracks explicit local assignments and binding-slot changes. Unlike
    /// `local_write_version`, SetCurrentValue (for example two-way user input)
    /// does not transfer assignment ownership.
    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    pub fn local_assignment_version(&self, property: &FerroProperty) -> u64 {
        self.values.local_assignment_version(property)
    }

    /// Clears a property's local value.
    pub fn clear_value<T: crate::StyledValue>(&self, property: &'static StyledProperty<T>) {
        self.values.clear_value(self, property);
    }

    /// Gets a property value.
    #[inline]
    pub fn get_value<T: crate::StyledValue>(&self, property: &'static StyledProperty<T>) -> T {
        self.values.get_value(self, property)
    }

    /// Reads a styled property's current value without cloning it. The callback
    /// may read other properties, but must not change this property's effective
    /// value while it is borrowed. Returning a reference to the value is not
    /// permitted by the callback's lifetime.
    pub fn with_value<T: crate::StyledValue, R>(
        &self,
        property: &'static StyledProperty<T>,
        read: impl FnOnce(&T) -> R,
    ) -> R {
        self.values.with_value(self, property, read)
    }

    /// Gets a property's base value: the value excluding animated values.
    /// Returns `None` if the value comes from inheritance or the default.
    pub fn get_base_value<T: crate::StyledValue>(&self, property: &'static StyledProperty<T>) -> Option<T> {
        self.values.get_base_value(property)
    }

    /// Gets the input currently held at local priority for a styled or attached
    /// property, before animation and coercion. Styles, inheritance and defaults
    /// are not local values. `None` means no local input; a nullable property's
    /// explicit local null is `Some(None)`. A local binding's last supplied value
    /// is included, but a binding with no supplied value creates no local input.
    ///
    /// Unlike diagnostics or `get_base_value`, this distinguishes a local input
    /// hidden by animation from a style value. Reading does not install a binding,
    /// evaluate a getter, coerce a value, raise notifications or mutate the store.
    /// Direct properties do not have this styled-value precedence storage.
    pub fn get_local_value<T: crate::StyledValue>(&self, property: &'static StyledProperty<T>) -> Option<T> {
        self.values.get_local_value(property)
    }

    /// Clears a styled/attached local input even when an animation hides it.
    /// Existing style/animation frames remain active. Unlike `clear_value`, this
    /// explicitly addresses the local base input rather than its effective slot.
    /// Native binding installation/removal semantics are unchanged: a retained
    /// local binding may supply another value later unless separately disposed.
    pub fn clear_local_value<T: crate::StyledValue>(&self, property: &'static StyledProperty<T>) {
        self.values.clear_local_value(self, property.as_property());
    }

    /// Removes the local binding and local input of a styled/attached property.
    /// Style and animation bindings are retained. The detached local binding is
    /// disposed before the local input is cleared, so source subscriptions end
    /// before the resulting property notification. A property-change callback
    /// can install another value or binding without a second clear erasing it.
    /// Unlike [`clear_local_value`](Self::clear_local_value), later publications
    /// from the removed binding cannot restore its value.
    pub fn clear_local_value_and_binding<T: crate::StyledValue>(&self, property: &'static StyledProperty<T>) {
        self.values.clear_local_value_and_binding(self, property.as_property());
    }

    /// Checks whether a property is animating.
    pub fn is_animating(&self, property: &FerroProperty) -> bool {
        self.values.is_animating(property)
    }

    /// Where every object keeps its property values, for a language binding that reads them there.
    #[doc(hidden)]
    pub const fn store_layout() -> crate::property_store::StoreLayout {
        crate::property_store::StoreLayout::at(std::mem::offset_of!(FerroObject, values))
    }

    /// Where that number is in an object.
    #[cfg(feature = "language-binding")]
    pub(crate) const NUMBER_PLACE: usize = std::mem::offset_of!(FerroObject, values) + ValueStore::NUMBER_PLACE;

    /// The number of the slot of the object in the table of the handles of the C ABI, 0 for an object without one: what a
    /// language binding keeps of the object is found by it.
    #[doc(hidden)]
    #[inline]
    pub fn record_number(&self) -> u32 {
        self.values.record_number()
    }

    /// Gives the object its number: for the table of the handles alone.
    #[doc(hidden)]
    #[inline]
    pub fn set_record_number(&self, number: u32) {
        self.values.set_record_number(number);
    }

    /// The priority of the value a styled property has, for a language binding.
    #[doc(hidden)]
    pub fn value_priority(&self, property: &'static FerroProperty) -> BindingPriority {
        self.values.get_priority(property)
    }

    /// Whether `set_current_value` gave a styled property its value, for a language binding.
    #[doc(hidden)]
    pub fn value_is_overridden(&self, property: &'static FerroProperty) -> bool {
        self.values.is_overridden_current_value(property)
    }

    /// Checks whether a styled property has a value assigned to it or a
    /// binding targeting it.
    pub fn is_set(&self, property: &FerroProperty) -> bool {
        self.values.is_set(property)
    }

    /// Whether a local-value binding targets this property, including direct
    /// properties and observable bindings. Unlike `is_set`, this does not rely
    /// on a styled property's effective-value entry. It does not inspect bindings
    /// at style/template priorities.
    pub fn has_local_value_binding(&self, property: &FerroProperty) -> bool {
        self.values.has_local_value_binding(property)
    }

    /// Whether the currently installed local binding expression is inside its
    /// synchronous attach/start call. This read does not evaluate a binding or
    /// change property values. Nested starts are tracked by expression identity;
    /// a replacement that has finished initializing is not mistaken for an
    /// outer expression that is still starting. The state resets on unwind.
    /// Style/animation expressions and plain observable bindings return false.
    pub fn is_local_binding_expression_initializing(&self, property: &FerroProperty) -> bool {
        self.values.is_local_binding_expression_initializing(property)
    }

    /// Sets a property value with local value priority.
    #[inline]
    pub fn set_value<T: crate::StyledValue>(&self, property: &'static StyledProperty<T>, value: T) {
        let property = property.stored();
        let Some(value) = value.into_storage_unless(|value| self.values.write_in_place(self, property, value, true)) else { return };
        match value_marker(&value) {
            Some(ValueMarker::Unset) => self.values.clear_value(self, property.as_property()),
            Some(ValueMarker::DoNothing) => {}
            None => {
                self.values.set_stored_value(self, property, value, BindingPriority::LocalValue);
            }
        }
    }

    /// Sets a local `Option<String>` styled property without allocating a `String` when
    /// the effective value is already an uncoerced local value equal to `value`.
    #[inline]
    pub fn set_local_option_str(
        &self,
        property: &'static StyledProperty<Option<String>>,
        value: Option<&str>,
    ) {
        self.values.set_local_option_str(self, property, value);
    }

    /// Sets a property value with the given priority. For priorities other
    /// than local value, disposing the returned handle removes the value.
    pub fn set_value_with_priority<T: crate::StyledValue>(
        &self,
        property: &'static StyledProperty<T>,
        value: T,
        priority: BindingPriority,
    ) -> Option<Rc<dyn IDisposable>> {
        self.set_stored_value_with_priority(property.stored(), value.into_storage(), priority)
    }

    /// [`set_value_with_priority`](Self::set_value_with_priority) with the value as the store
    /// keeps it: compiled once for each storage type.
    pub(crate) fn set_stored_value_with_priority<S: crate::StyledValue>(
        &self,
        property: &'static StoredProperty<S>,
        value: S,
        priority: BindingPriority,
    ) -> Option<Rc<dyn IDisposable>> {
        crate::unless_refused!(Self::validate_priority(priority), return None);
        match value_marker(&value) {
            Some(ValueMarker::Unset) => {
                if priority == BindingPriority::LocalValue {
                    self.values.clear_value(self, property.as_property());
                }
                None
            }
            Some(ValueMarker::DoNothing) => None,
            None => self.values.set_stored_value(self, property, value, priority),
        }
    }

    /// Gives a styled property the value that a template has for it: what
    /// [`set_value_with_priority`](Self::set_value_with_priority) with the priority of a template does, without a handle
    /// that takes the value away again. For the build functions of templates.
    #[doc(hidden)]
    pub fn set_template_value<T: crate::StyledValue>(&self, property: &'static StyledProperty<T>, value: T) {
        if value_marker(&value).is_none() {
            self.values.set_template_value(self, property.as_property(), Rc::new(value));
        }
    }

    /// Has a styled property follow the property `source` of the templated parent: what a one-way template binding
    /// without a converter does, without an expression of its own. `false`, with nothing done, where that needs one.
    #[doc(hidden)]
    pub fn follow_templated_parent(&self, property: &'static FerroProperty, source: &'static FerroProperty) -> bool {
        self.values.follow_templated_parent(self, property, source)
    }

    /// Has a property follow the property `source` of the templated parent, as a template binding does that nobody asks
    /// for its expression. For templates written in code.
    #[doc(hidden)]
    pub fn bind_to_templated_parent(&self, property: &'static FerroProperty, source: &'static FerroProperty) {
        if !self.follow_templated_parent(property, source) {
            let binding = crate::data::TemplateBinding::default();
            binding.set_property(Some(source));
            let _expression = self.bind_binding(property, &binding);
        }
    }

    /// Has properties of the object follow properties of `source`, one after the other and each unless it is set already:
    /// what a binding of each to the observable of the property says, until the result is disposed or dropped. The priority
    /// is below that of a local value, and the properties are styled ones without data validation.
    #[doc(hidden)]
    pub fn follow_unset(
        &self,
        source: &FerroObject,
        priority: BindingPriority,
        rows: &[crate::property_store::FollowRow],
    ) -> Rc<dyn IDisposable> {
        self.values.follow_unset(self, source, priority, rows)
    }

    /// Has a property of the object have what `read` makes of others of it, `sources`: what a binding to the latest values of all of them says, until the
    /// result is disposed or dropped. The priority is below that of a local value, and the property is a styled one without data validation. `read` is given
    /// the object twice, as the target and the source ([`FollowRow::read`](crate::property_store::FollowRow::read)).
    #[doc(hidden)]
    pub fn follow_own(
        &self,
        property: &'static FerroProperty,
        sources: &[&'static FerroProperty],
        priority: BindingPriority,
        read: fn(&FerroObject, &FerroObject) -> BoxedValue,
    ) -> Rc<dyn IDisposable> {
        self.values.follow_own(self, property, sources, priority, read)
    }

    /// Sets the value of a property without changing its value source.
    ///
    /// This is used by a component that programmatically sets the value of
    /// one of its own properties without disabling an application's declared
    /// use of the property: the effective value changes, but existing
    /// bindings and styles continue to work. The new value has the
    /// property's current priority.
    pub fn set_current_value<T: crate::StyledValue>(&self, property: &'static StyledProperty<T>, value: T) {
        self.set_current_stored_value(property.stored(), value.into_storage());
    }

    /// [`set_current_value`](Self::set_current_value) with the value as the store keeps it.
    pub(crate) fn set_current_stored_value<S: crate::StyledValue>(&self, property: &'static StoredProperty<S>, value: S) {
        let property = property.as_property();
        match value_marker(&value) {
            Some(ValueMarker::Unset) => self.values.clear_value(self, property),
            Some(ValueMarker::DoNothing) => {}
            None => self.values.set_current_stored_value(self, property, value),
        }
    }

    /// Releases a temporary [`set_current_value`](Self::set_current_value) override
    /// and restores the property's live value source without removing bindings.
    ///
    /// At local priority, SetCurrentValue replaces the local input itself, so
    /// `previous_local_value` restores the input captured before the override.
    /// At every other priority this argument is ignored: active animation and
    /// style entries, inheritance, or the default supply the restored value.
    /// A local input updated underneath an animation is retained. No stale
    /// captured animation or style value is published during restoration.
    ///
    /// Callers must first verify that they still own the temporary effective
    /// value; this method does not identify its owner. To restore an intentional
    /// current-value override that preceded the temporary one, use
    /// `set_current_value` with that earlier value instead.
    pub fn restore_current_value<T: crate::StyledValue>(
        &self,
        property: &'static StyledProperty<T>,
        previous_local_value: T,
    ) {
        self.values.restore_current_value(self, property, previous_local_value);
    }

    /// Binds a property to a binding. Returns the binding expression which
    /// represents the binding instance on this object.
    pub fn bind_binding(
        &self,
        property: &'static FerroProperty,
        binding: &dyn BindingBase,
    ) -> Rc<dyn BindingExpressionBase> {
        self.bind_binding_with_anchor(property, binding, None)
    }

    /// Binds a property to a binding.
    ///
    /// Some bindings need context to locate their source: a data context,
    /// named elements or resources. If this object is not an element, or is
    /// not yet attached to the tree, `anchor` provides that context.
    pub fn bind_binding_with_anchor(
        &self,
        property: &'static FerroProperty,
        binding: &dyn BindingBase,
        anchor: Option<&Ref<FerroObject>>,
    ) -> Rc<dyn BindingExpressionBase> {
        crate::perf_count!(BindingsInstanced);
        let before = crate::refusal::count();
        let expression = binding.create_instance(self, Some(property), anchor);
        if crate::refusal::since(before) {
            return expression;
        }
        self.values.add_binding_expression(self, property, expression)
    }

    /// Binds a property to a binding at the given priority, whatever the
    /// default priority of the binding is. Disposing the returned expression
    /// removes the binding.
    ///
    /// An addition (no upstream counterpart): the values of WinUI's visual
    /// states are bound at [`BindingPriority::Animation`].
    pub fn bind_binding_with_priority(
        &self,
        property: &'static FerroProperty,
        binding: &dyn BindingBase,
        priority: BindingPriority,
        anchor: Option<&Ref<FerroObject>>,
    ) -> Rc<dyn BindingExpressionBase> {
        let before = crate::refusal::count();
        Self::validate_priority(priority);
        crate::perf_count!(BindingsInstanced);
        let expression = binding.create_instance(self, Some(property), anchor);
        if crate::refusal::since(before) {
            return expression;
        }
        self.values.add_binding_expression_with_priority(self, property, expression, priority)
    }

    /// Gets a binding to a property of this object: the indexer taking an
    /// [`IndexerDescriptor`](crate::data::IndexerDescriptor)
    /// (`source[!Property]` is `source.indexer(&Property.bind())`).
    pub fn indexer(&self, binding: &crate::data::IndexerDescriptor) -> crate::data::IndexerBinding {
        let property = binding.property.expect("The IndexerDescriptor has no property.");
        crate::data::IndexerBinding::new(self.to_ref(), property, binding.mode)
    }

    /// Binds the property of an
    /// [`IndexerDescriptor`](crate::data::IndexerDescriptor) to a binding:
    /// the setter of the indexer (`target[!Property] = binding` is
    /// `target.bind_indexer(&Property.bind(), &binding)`).
    pub fn bind_indexer(
        &self,
        binding: &crate::data::IndexerDescriptor,
        value: &dyn BindingBase,
    ) -> Rc<dyn BindingExpressionBase> {
        let property = binding.property.expect("The IndexerDescriptor has no property.");
        self.bind_binding(property, value)
    }

    /// The binding expression that is currently active on the property, if
    /// any.
    pub(crate) fn get_expression(&self, property: &'static FerroProperty) -> Option<Rc<dyn BindingExpressionBase>> {
        self.values.get_expression(self, property)
    }

    pub(crate) fn get_local_expression(&self, property: &'static FerroProperty) -> Option<Rc<dyn BindingExpressionBase>> {
        self.values.get_local_expression(property)
    }

    /// Binds a property to an observable.
    pub fn bind<T: crate::StyledValue>(
        &self,
        property: &'static StyledProperty<T>,
        source: Rc<dyn IObservable<T>>,
        priority: BindingPriority,
    ) -> Rc<dyn IDisposable> {
        crate::unless_refused!(Self::validate_priority(priority), return crate::reactive::Disposable::empty());
        self.values.add_binding(
            self, property, source, priority, LocalValueBindingObserver::start_typed, BindingSource::typed,
        )
    }

    /// Has the local value of a property follow another property of the object: what a binding to the observable of `read`
    /// for that property does, in one block of memory.
    #[doc(hidden)]
    pub fn bind_to_own<T: crate::StyledValue>(
        &self,
        property: &'static StyledProperty<T>,
        source: &'static FerroProperty,
        read: fn(&FerroObject) -> T,
    ) {
        if property.stored().get_metadata_for(self).enable_data_validation().unwrap_or(false) {
            let observable = crate::ferro_object_extensions::observable_of(self, source, read);
            let _binding = self.bind(property, observable, BindingPriority::LocalValue);
            return;
        }
        self.values.bind_to_own(self, property, source, read);
    }

    /// Binds a property to an observable of binding values.
    pub fn bind_value<T: crate::StyledValue>(
        &self,
        property: &'static StyledProperty<T>,
        source: Rc<dyn IObservable<BindingValue<T>>>,
        priority: BindingPriority,
    ) -> Rc<dyn IDisposable> {
        crate::unless_refused!(Self::validate_priority(priority), return crate::reactive::Disposable::empty());
        self.values.add_binding(
            self, property, source, priority, LocalValueBindingObserver::start_value, BindingSource::value,
        )
    }

    /// Binds a property to an observable of untyped values.
    pub fn bind_untyped<T: crate::StyledValue>(
        &self,
        property: &'static StyledProperty<T>,
        source: Rc<dyn IObservable<BoxedValue>>,
        priority: BindingPriority,
    ) -> Rc<dyn IDisposable> {
        crate::unless_refused!(Self::validate_priority(priority), return crate::reactive::Disposable::empty());
        self.values.add_boxed_binding(self, property, source, priority)
    }

    /// Coerces the specified property.
    pub fn coerce_value(&self, property: &'static FerroProperty) {
        self.values.coerce_value(self, property);
    }

    /// Restores a styled property's current uncoerced inputs without invoking
    /// its coercion callback or replacing local values, bindings or style frames.
    /// Raises the usual effective/base notifications when their values change.
    /// An unset property or a property without coercion needs no change.
    pub fn reset_coercion(&self, property: &'static FerroProperty) {
        self.values.reset_coercion(self, property);
    }

    // --- direct properties ------------------------------------------------

    /// Gets a direct property value.
    pub fn get_direct_value<T: PropertyValue>(&self, property: &'static DirectPropertyBase<T>) -> T {
        property.get_on(self)
    }

    /// Sets a direct property value.
    pub fn set_direct_value<T: PropertyValue>(&self, property: &'static DirectPropertyBase<T>, value: T) {
        property.set_on(self, value);
    }

    /// Resets a direct property to its unset value.
    pub fn clear_direct_value<T: PropertyValue>(&self, property: &'static DirectPropertyBase<T>) {
        direct_property::clear(self, property.as_property());
    }

    /// Sets a direct property from what a binding gave: this very property, which the binding found for the object when it began.
    pub(crate) fn set_direct_value_unchecked<T: PropertyValue>(
        &self,
        property: &'static DirectPropertyBase<T>,
        value: BindingValue<T>,
    ) {
        let kind = value.value_type();
        let (value, error) = value.into_value_and_error();
        let value = match value {
            Some(value) if direct_property::sets(kind) => Some(value),
            None if direct_property::sets_unset(kind) => Some(property.get_unset_value_for(self)),
            _ => None,
        };
        if let Some(value) = value {
            property.write(self, value);
        }
        direct_property::tell_validation(self, property.as_property(), kind, error);
    }

    /// Binds a direct property to an observable.
    pub fn bind_direct<T: PropertyValue>(
        &self,
        property: &'static DirectPropertyBase<T>,
        source: Rc<dyn IObservable<T>>,
    ) -> Rc<dyn IDisposable> {
        let Some(property) = self.writable_direct(property) else { return crate::reactive::Disposable::empty() };
        self.values.add_direct_binding(self, property, source, DirectBindingObserver::start_typed)
    }

    /// Binds a direct property to an observable of binding values.
    pub fn bind_direct_value<T: PropertyValue>(
        &self,
        property: &'static DirectPropertyBase<T>,
        source: Rc<dyn IObservable<BindingValue<T>>>,
    ) -> Rc<dyn IDisposable> {
        let Some(property) = self.writable_direct(property) else { return crate::reactive::Disposable::empty() };
        self.values.add_direct_binding(self, property, source, DirectBindingObserver::start_value)
    }

    /// Binds a direct property to an observable of untyped values.
    pub fn bind_direct_untyped<T: PropertyValue>(
        &self,
        property: &'static DirectPropertyBase<T>,
        source: Rc<dyn IObservable<BoxedValue>>,
    ) -> Rc<dyn IDisposable> {
        self.bind_direct_boxed(property.as_property(), source)
    }

    fn bind_direct_boxed(&self, property: &'static FerroProperty, source: Rc<dyn IObservable<BoxedValue>>) -> Rc<dyn IDisposable> {
        match direct_property::property_to_bind(self, property) {
            Some(property) => self.values.add_direct_boxed_binding(self, property, source),
            None => crate::reactive::Disposable::empty(),
        }
    }

    fn writable_direct<T: PropertyValue>(
        &self,
        property: &'static DirectPropertyBase<T>,
    ) -> Option<&'static DirectPropertyBase<T>> {
        direct_property::property_to_bind(self, property.as_property())?.as_direct::<T>()
    }

    /// Sets the backing field of a direct property, raising a change
    /// notification if the value changed. Returns true if it changed.
    pub fn set_and_raise<T: PropertyValue>(
        &self,
        property: &'static DirectPropertyBase<T>,
        field: &RefCell<T>,
        value: T,
    ) -> bool {
        if value_equals(&*field.borrow(), &value) {
            return false;
        }
        let old = field.replace(value.clone());
        self.raise_direct_value_changed(property, &old, &value);
        true
    }

    /// [`set_and_raise`](Self::set_and_raise) for `Copy` values stored in a
    /// [`Cell`].
    pub fn set_and_raise_cell<T: PropertyValue + Copy>(
        &self,
        property: &'static DirectPropertyBase<T>,
        field: &Cell<T>,
        value: T,
    ) -> bool {
        let old = field.get();
        if value_equals(&old, &value) {
            return false;
        }
        field.set(value);
        self.raise_direct_value_changed(property, &old, &value);
        true
    }

    // --- untyped access ---------------------------------------------------

    /// Gets a property value as an untyped value.
    #[inline]
    pub fn get_value_untyped(&self, property: &'static FerroProperty) -> BoxedValue {
        // A styled property is read by its codec directly: one call, as the typed route of its
        // value type was (#997).
        match property.styled_codec_if_any() {
            Some(codec) => codec.get_value_boxed(self),
            None => property.routes().route_get_value(self),
        }
    }

    /// Lends a property value to `f` as an untyped value: a styled property without a box.
    #[inline]
    pub(crate) fn with_value_untyped<R>(&self, property: &'static FerroProperty, f: impl FnOnce(&dyn AnyValue) -> R) -> R {
        match property.styled_codec_if_any() {
            Some(codec) => {
                let mut f = Some(f);
                let mut result = None;
                codec.with_value(self, &mut |value| result = f.take().map(|f| f(value)));
                result.expect("a codec lends the value once")
            }
            None => f(&*property.routes().route_get_value(self)),
        }
    }

    /// Sets a property from an untyped value, which must hold exactly the
    /// property's value type or the unset marker.
    #[inline]
    pub fn set_value_untyped(
        &self,
        property: &'static FerroProperty,
        value: &dyn Any,
        priority: BindingPriority,
    ) -> Option<Rc<dyn IDisposable>> {
        // A styled property is written by its codec directly: one call, as the typed route of its
        // value type was (#997).
        match property.styled_codec_if_any() {
            Some(codec) => codec.set_value(self, value, priority),
            None => {
                direct_property::set_untyped(self, property, value);
                None
            }
        }
    }

    /// Sets a property whose value type is `T` with local value priority, from the value
    /// itself: a styled (or attached) property takes it as [`set_value`](Self::set_value)
    /// does, a direct property as [`set_direct_value`](Self::set_direct_value), with no
    /// untyped value and no copy of it. The value is given back when `T` is not the value type
    /// of the property; [`set_value_untyped`](Self::set_value_untyped) converts it then.
    ///
    /// Inlined into its caller: the declarative layer has one call for a value type and runs it
    /// for every value it writes, and a call of its own costs more than the choice it makes.
    #[inline(always)]
    pub fn try_set_value_typed<T: crate::StyledValue>(&self, property: &'static FerroProperty, value: T) -> Result<(), T> {
        if let Some(styled) = property.as_styled::<T>() {
            self.set_value(styled, value);
            Ok(())
        } else if let Some(direct) = property.as_direct::<T>() {
            self.set_direct_value(direct, value);
            Ok(())
        } else {
            Err(value)
        }
    }

    /// [`set_current_value`](Self::set_current_value) with an untyped value.
    pub fn set_current_value_untyped(&self, property: &'static FerroProperty, value: &dyn Any) {
        match property.styled_codec_if_any() {
            Some(codec) => crate::styled_property::set_current_untyped(self, property, codec, value),
            None => direct_property::set_untyped(self, property, value),
        }
    }

    /// Clears a property's local value.
    pub fn clear_value_untyped(&self, property: &'static FerroProperty) {
        if property.is_direct() {
            direct_property::clear(self, property);
        } else {
            self.values.clear_value(self, property);
        }
    }

    /// Binds a property to an observable of untyped values.
    pub fn bind_property_untyped(
        &self,
        property: &'static FerroProperty,
        source: Rc<dyn IObservable<BoxedValue>>,
        priority: BindingPriority,
    ) -> Rc<dyn IDisposable> {
        if property.is_direct() {
            return self.bind_direct_boxed(property, source);
        }
        crate::unless_refused!(Self::validate_priority(priority), return crate::reactive::Disposable::empty());
        self.values.add_boxed_binding(self, property, source, priority)
    }

    // --- change notification ----------------------------------------------

    #[inline]
    fn add_listener(&self, property_id: u32, handler: Rc<PropertyChangedHandler>) -> u64 {
        self.add_hearer(Hearer::One(property_id, handler), 1)
    }

    fn add_hearer(&self, hearer: Hearer, count: u32) -> u64 {
        let token = self.property_changed.add(hearer, count);
        #[cfg(feature = "language-binding")]
        crate::language_binding::listener_added(self);
        token
    }

    /// Whether the object has listeners of its changes.
    #[cfg(feature = "language-binding")]
    #[inline]
    pub(crate) fn has_listeners(&self) -> bool {
        self.property_changed.with(|state| state.is_some())
    }

    /// The properties the listeners of the object were added for.
    #[cfg(feature = "language-binding")]
    pub(crate) fn listened_properties(&self) -> crate::language_binding::Marks {
        use crate::language_binding::Marks;
        self.property_changed.with(|state| {
            let mut marks = Marks::default();
            let entries = state.iter().flat_map(|state| state.entries.iter());
            entries.for_each(|(_, hearer)| {
                hearer.for_each_property(|id| marks = marks.and(if id == WILDCARD_PROPERTY_ID { Marks::ALL } else { Marks::of(id) }))
            });
            marks
        })
    }

    /// Subscribes to property changes on this object. Dropping the returned
    /// guard unsubscribes (#1911); [`Subscription::detach`](crate::reactive::Subscription::detach)
    /// keeps the handler for the life of the object and gives a handle that
    /// can still dispose it.
    pub fn property_changed(
        &self,
        handler: impl Fn(&FerroPropertyChangedEventArgs<'_>) + 'static,
    ) -> crate::reactive::Subscription {
        let token = self.add_listener(WILDCARD_PROPERTY_ID, Rc::new(handler));
        let weak = self.to_weak();
        crate::reactive::Subscription::new(Disposable::create(move || {
            if let Some(this) = weak.upgrade() {
                this.property_changed.remove(token);
            }
        }))
    }

    /// Subscribes `handler` to effective changes of the single property `property_id` on this
    /// object. Unlike [`property_changed`](Self::property_changed), unrelated properties (and
    /// inherited property walks for other properties) skip this listener in O(1).
    #[doc(hidden)]
    pub fn property_changed_for(
        &self,
        property_id: u32,
        handler: impl Fn(&FerroPropertyChangedEventArgs<'_>) + 'static,
    ) -> crate::reactive::Subscription {
        let token = self.add_listener(property_id, Rc::new(handler));
        let weak = self.to_weak();
        crate::reactive::Subscription::new(Disposable::create(move || {
            if let Some(this) = weak.upgrade() {
                this.property_changed.remove(token);
            }
        }))
    }

    /// Subscribes `handler` to property changes on this object and returns
    /// the token that [`remove_property_changed_handler`](Self::remove_property_changed_handler)
    /// takes: [`property_changed`](Self::property_changed) for a subscriber
    /// that keeps the object and the token itself, so that no handle is made.
    pub fn add_property_changed_handler(&self, handler: Rc<dyn Fn(&FerroPropertyChangedEventArgs<'_>)>) -> u64 {
        self.add_listener(WILDCARD_PROPERTY_ID, handler)
    }

    /// Subscribes `handler` to effective changes of the single property `property_id` and returns
    /// the token that [`remove_property_changed_handler`](Self::remove_property_changed_handler)
    /// takes.
    #[doc(hidden)]
    pub fn add_property_changed_handler_for(
        &self,
        property_id: u32,
        handler: Rc<dyn Fn(&FerroPropertyChangedEventArgs<'_>)>,
    ) -> u64 {
        self.add_listener(property_id, handler)
    }

    /// Has `object`, which the template of this one made, hear of the properties that the first `count` items of a list
    /// follow, as one subscription for each of them would. The token of the first; the others have those that come next.
    pub(crate) fn add_template_follower(&self, object: &FerroObject, shape: &Rc<TemplateShape>, count: u32) -> u64 {
        self.add_hearer(Hearer::Templated(count, object.to_weak(), shape.clone()), shape.followers(count as usize))
    }

    /// Has each subscription of [`add_template_follower`](Self::add_template_follower) wait for a handler of its own.
    pub(crate) fn split_template_follower(&self, first: u64) {
        self.property_changed.split(first);
    }

    /// Has the rows of [`follow_unset`](Self::follow_unset) hear of their properties, as a subscription for each would.
    /// The token of the first; the others have those that come next.
    pub(crate) fn add_rows_that_follow(&self, rows: &Rc<Followed>) -> u64 {
        self.add_hearer(Hearer::Rows(Rc::downgrade(rows)), rows.sources().len() as u32)
    }

    /// Has `listener` hear the changes of a property, as a handler of that property does.
    pub(crate) fn add_property_listener(&self, property: &FerroProperty, listener: Weak<dyn PropertyListener>) -> u64 {
        self.add_hearer(Hearer::Listener(property.id(), listener), 1)
    }

    /// Gives `listener` the subscription with `token`, which is to `property`, at its place among the others
    /// ([`split_template_follower`](Self::split_template_follower)).
    pub(crate) fn give_to_property_listener(&self, token: u64, property: &FerroProperty, listener: Weak<dyn PropertyListener>) {
        self.property_changed.replace(token, Hearer::Listener(property.id(), listener));
    }

    /// Ends the subscriptions with `count` tokens from `first` on.
    pub(crate) fn remove_property_changed_handlers(&self, first: u64, count: u32) {
        self.property_changed.remove_all(first, count);
    }

    /// Ends a subscription of [`add_property_changed_handler`](Self::add_property_changed_handler).
    pub fn remove_property_changed_handler(&self, token: u64) -> bool {
        self.property_changed.remove(token)
    }

    /// Observes writes of a changed local input to a styled property when
    /// coercion preserves the effective value. The input is already stored
    /// when the handler runs. Ordinary effective changes use
    /// [`property_changed`](Self::property_changed).
    pub fn suppressed_local_value_changed(
        &self,
        property: &'static FerroProperty,
        handler: impl Fn(&FerroObject) + 'static,
    ) -> Rc<dyn IDisposable> {
        SUPPRESSED_LOCAL_VALUES.with(|hooks| {
            hooks.set(Some((Self::has_suppressed_local_value_handlers_core, Self::notify_suppressed_local_value_changed_core)))
        });
        let handlers = self.instance_data::<SuppressedLocalValueHandlers>().unwrap_or_else(|| {
            let handlers = Rc::new(SuppressedLocalValueHandlers::default());
            self.set_instance_data(Some(handlers.clone()));
            handlers
        });
        let token = handlers.0.add(Rc::new(move |owner, changed| {
            if changed == property {
                handler(owner);
            }
        }));
        let handlers = Rc::downgrade(&handlers);
        Disposable::create(move || {
            if let Some(handlers) = handlers.upgrade() {
                handlers.0.remove(token);
            }
        })
    }

    // One copy: the coerced write of every value type calls it.
    #[inline(never)]
    pub(crate) fn has_suppressed_local_value_handlers(&self) -> bool {
        SUPPRESSED_LOCAL_VALUES.with(Cell::get).is_some_and(|(has, _)| has(self))
    }

    fn has_suppressed_local_value_handlers_core(&self) -> bool {
        self.instance_data::<SuppressedLocalValueHandlers>()
            .is_some_and(|handlers| !handlers.0.is_empty())
    }

    // One copy: the coerced write of every value type calls it.
    #[inline(never)]
    pub(crate) fn notify_suppressed_local_value_changed(&self, property: &'static FerroProperty) {
        if let Some((_, notify)) = SUPPRESSED_LOCAL_VALUES.with(Cell::get) {
            notify(self, property);
        }
    }

    fn notify_suppressed_local_value_changed_core(&self, property: &'static FerroProperty) {
        if let Some(handlers) = self.instance_data::<SuppressedLocalValueHandlers>() {
            for (_, handler) in handlers.0.snapshot().iter() {
                handler(self, property);
            }
        }
    }

    /// The number of subscribers to property changes on this object (a
    /// diagnostics member, used by tests to verify that subscriptions are
    /// released).
    pub fn property_changed_subscriber_count(&self) -> usize {
        self.property_changed.len()
    }

    /// Whether nobody observes an effective-value change of `property` on this object:
    /// the class uses the base no-op `on_property_changed_core`/`on_property_changed`,
    /// the property has no observers or selector tests, no instance listener hears `property`,
    /// and no language-binding hook needs to run.
    #[inline]
    pub(crate) fn is_change_unheard(&self, property: &'static FerroProperty) -> bool {
        let vt = self.vt();
        if !std::ptr::fn_addr_eq(vt.on_property_changed_core, base_on_property_changed_core as fn(&FerroObject, &FerroPropertyChangedEventArgs<'_>))
            || !std::ptr::fn_addr_eq(vt.on_property_changed, base_on_property_changed as fn(&FerroObject, &FerroPropertyChangedEventArgs<'_>))
            || property.is_tested()
            || property.changed().has_observers()
            || self.property_changed.may_hear(property.id())
        {
            return false;
        }
        #[cfg(feature = "language-binding")]
        if self.record_number() != 0 || crate::language_binding::is_there() {
            return false;
        }
        true
    }

    /// Raises a property changed notification.
    pub fn raise_property_changed<T: PropertyValue>(
        &self,
        property: &'static FerroProperty,
        old_value: Option<&T>,
        new_value: &T,
        priority: BindingPriority,
        is_effective_value: bool,
    ) {
        self.raise_property_changed_values(property, old_value.map(|v| v as &dyn Any), new_value, priority, is_effective_value);
    }

    /// [`raise_property_changed`](Self::raise_property_changed) with values
    /// that are already untyped (compiled once, not per value type).
    ///
    /// One function for all who set a styled value, not a part of each of them (docs/porting/desktop-performance.md, section 9.186).
    #[inline(never)]
    pub(crate) fn raise_property_changed_values(
        &self,
        property: &'static FerroProperty,
        old_value: Option<&dyn Any>,
        new_value: &dyn Any,
        priority: BindingPriority,
        is_effective_value: bool,
    ) {
        // Before anybody hears of it: who does may read what an object inherits.
        #[cfg(feature = "language-binding")]
        if is_effective_value && property.inherits() {
            crate::property_store::inherited_value_changes();
        }
        let e = FerroPropertyChangedEventArgs::new(self, property, old_value, new_value, priority, is_effective_value);
        self.notify_property_changed(&e);
    }

    /// Whether somebody listens to the changes of `property` on the object itself.
    #[cfg(any(test, feature = "language-binding"))]
    #[inline]
    pub(crate) fn is_listened_to(&self, property: &FerroProperty) -> bool {
        self.property_changed.hears_property(property.id())
    }

    /// Whether a change of the inherited `property` that reaches this object from an ancestor
    /// is heard here: by a listener of the object, by a handler of the property for its class
    /// or by a change handler of its class. Where it is not, the change is not raised on the
    /// object (FerroUI deviation, desktop-performance.md section 9.101).
    #[inline(always)]
    pub(crate) fn hears_inherited(&self, property: &'static FerroProperty) -> bool {
        let is_heard = property.changed().hears_inherited(self, property) || self.property_changed.hears_property(property.id());
        #[cfg(feature = "language-binding")]
        let is_heard = is_heard || crate::language_binding::hears_beside_class(self, property);
        is_heard
    }

    #[inline(never)]
    pub(crate) fn raise_inherited_property_changed(
        &self,
        property: &'static FerroProperty,
        old_value: &dyn Any,
        new_value: &dyn Any,
        priority: BindingPriority,
    ) {
        let e = FerroPropertyChangedEventArgs::new(
            self, property, Some(old_value), new_value, priority, true,
        ).from_inheritance();
        self.notify_property_changed(&e);
    }

    /// Tells a change to all who hear it: the classes of the object, the handlers of the property, and those who listen to the object. Whether there is
    /// anybody is asked here, and a call is made for those who hear alone: most changes are heard by nobody.
    #[inline(always)]
    fn notify_property_changed(&self, e: &FerroPropertyChangedEventArgs<'_>) {
        if e.property().is_tested() {
            self.tell_tested_change(e);
        } else {
            self.tell_change(e);
        }
    }

    /// A selector asks what the property is: those who hear of the change later than others are not up to date before it is told
    /// ([`is_tested_property_told`]).
    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn tell_tested_change(&self, e: &FerroPropertyChangedEventArgs<'_>) {
        let _told = TestedTold::begin();
        self.tell_change(e);
    }

    #[inline(always)]
    fn tell_change(&self, e: &FerroPropertyChangedEventArgs<'_>) {
        #[cfg(feature = "language-binding")]
        if e.is_effective_value_change() && crate::language_binding::settle(self, e) {
            return;
        }
        crate::perf_count!(PropertyChangesRaised);
        self.on_property_changed_core(e);

        if e.is_effective_value_change() {
            crate::perf_count!(PropertyChangesEffective);
            #[cfg(feature = "language-binding")]
            let after = crate::language_binding::take_after_handlers(e.property());
            e.property().notify_changed(e);
            #[cfg(feature = "language-binding")]
            if let Some(tell) = after {
                tell(self, e);
            }
            self.tell_listeners(e);
        }
    }

    /// Tells a change to those who listen to the object.
    #[inline(always)]
    pub(crate) fn tell_listeners(&self, e: &FerroPropertyChangedEventArgs<'_>) {
        if self.property_changed.may_hear(e.property().id()) {
            self.tell_those_who_hear(e);
        }
    }

    #[inline(never)]
    fn tell_those_who_hear(&self, e: &FerroPropertyChangedEventArgs<'_>) {
        let id = e.property().id();
        if let Some((snapshot, first)) = self.property_changed.snapshot_for(id) {
            crate::perf_count!(PropertyChangesWithObjectListeners);
            snapshot.entries[first..].iter().for_each(|(_, hearer)| hearer.tell(id, e));
        }
    }

    /// Raises a property changed notification for a direct property.
    pub fn raise_direct_property_changed<T: PropertyValue>(
        &self,
        property: &'static DirectPropertyBase<T>,
        old_value: &T,
        new_value: &T,
    ) {
        self.raise_direct_value_changed(property, old_value, new_value);
    }

    /// The same for every value type. A direct value is always the one that holds, and it is a local one: who sets it does not say so each time.
    #[inline(never)]
    fn raise_direct_value_changed(&self, property: &'static FerroProperty, old_value: &dyn Any, new_value: &dyn Any) {
        self.notify_property_changed(&FerroPropertyChangedEventArgs::new(self, property, Some(old_value), new_value, BindingPriority::LocalValue, true));
    }

    pub(crate) fn validate_priority(priority: BindingPriority) {
        if priority < BindingPriority::Animation || priority >= BindingPriority::Inherited {
            crate::refuse!(Argument, return, "Invalid priority {priority:?}");
        }
    }
}

crate::ferro_thread_local! {
    /// How many changes of properties that selectors ask about are being told, one within the other.
    static TESTED_TOLD: Cell<u32> = const { Cell::new(0) };
}

/// Such a change, while it is told.
struct TestedTold;

impl TestedTold {
    fn begin() -> Self {
        TESTED_TOLD.with(|told| told.set(told.get() + 1));
        Self
    }
}

impl Drop for TestedTold {
    fn drop(&mut self) {
        TESTED_TOLD.with(|told| told.set(told.get() - 1));
    }
}

/// Whether a change of a property that a selector asks about is being told now: its value is the new one, and who listens may not know yet.
#[inline]
pub(crate) fn is_tested_property_told() -> bool {
    TESTED_TOLD.with(Cell::get) != 0
}

impl fmt::Debug for FerroObject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.get_type().name())
    }
}

/// A marker held by a value of an untyped ("any value") property type.
enum ValueMarker {
    Unset,
    DoNothing,
}

/// Detects the unset and do-nothing markers in a value of an untyped
/// property type (`BoxedValue` or `Option<BoxedValue>`). For every other
/// value type this folds to a constant `None`.
#[inline]
fn value_marker<T: 'static>(value: &T) -> Option<ValueMarker> {
    let any: &dyn Any = value;
    let boxed = match any.downcast_ref::<BoxedValue>() {
        Some(boxed) => boxed,
        None => any.downcast_ref::<Option<BoxedValue>>()?.as_ref()?,
    };
    if boxed.is::<crate::UnsetValueType>() {
        Some(ValueMarker::Unset)
    } else if boxed.is::<crate::DoNothingType>() {
        Some(ValueMarker::DoNothing)
    } else {
        None
    }
}

#[cfg(test)]
#[path = "property_changed_listeners_tests.rs"]
mod property_changed_listeners_tests;
