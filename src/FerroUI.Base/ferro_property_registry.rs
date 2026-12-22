use crate::direct_property::DirectPropertyDyn;
use crate::{DirectPropertyBase, FerroObject, FerroProperty, PropertyValue, TypeInfo};
use rustc_hash::FxHashMap;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

type TypeKey = *const TypeInfo;
type PropertyList = Rc<Vec<&'static FerroProperty>>;

#[derive(Default)]
struct Inner {
    properties: HashMap<u32, &'static FerroProperty>,
    registered: HashMap<TypeKey, HashMap<u32, &'static FerroProperty>>,
    attached: HashMap<TypeKey, HashMap<u32, &'static FerroProperty>>,
    direct: HashMap<TypeKey, HashMap<u32, &'static dyn DirectPropertyDyn>>,
    registered_cache: HashMap<TypeKey, PropertyList>,
    attached_cache: HashMap<TypeKey, PropertyList>,
    direct_cache: HashMap<TypeKey, PropertyList>,
    inherited_cache: HashMap<TypeKey, PropertyList>,
    /// The direct property a class answers for a property identity with:
    /// what the walk of `direct` from the class to its bases finds, kept
    /// for each (class, identity) that was asked about. Dropped whenever a
    /// direct property is registered.
    direct_for: FxHashMap<(TypeKey, u32), Option<&'static dyn DirectPropertyDyn>>,
}

/// The failure of [`FerroPropertyRegistry::get_registered_direct_for`], compiled once instead of
/// once for each value type.
#[cold]
#[inline(never)]
fn direct_not_registered(owner: &'static TypeInfo, property: &FerroProperty, o: &FerroObject) {
    crate::refuse!(Argument, (), "Property '{}.{}' not registered on '{}'", owner, property.name(), o.get_type())
}

/// Tracks registered property definitions.
#[derive(Default)]
pub struct FerroPropertyRegistry {
    inner: RefCell<Inner>,
}

fn key(type_: &'static TypeInfo) -> TypeKey {
    type_ as TypeKey
}

/// Makes the properties of `type_` and its base types known before a lookup answers: their
/// static initialisation registers the properties they declare, and, with the tables of types,
/// the properties they register on their first use are registered too
/// ([`TypeInfo::ensure_first_use_properties`]). A type is listed in full whether or not it has
/// an instance, as when the managed runtime runs the class constructors of the type and its base
/// types for reflection.
fn ensure_known(type_: &'static TypeInfo) {
    type_.ensure_class_init();
    type_.ensure_first_use_properties();
}

fn collect(
    map: &HashMap<TypeKey, HashMap<u32, &'static FerroProperty>>,
    type_: &'static TypeInfo,
    walk_bases: bool,
    out: &mut Vec<&'static FerroProperty>,
) {
    let mut current = Some(type_);
    while let Some(t) = current {
        if let Some(props) = map.get(&key(t)) {
            let start = out.len();
            out.extend(props.values().copied());
            // Keep a stable, registration-ordered listing per type.
            out[start..].sort_by_key(|p| p.id());
        }
        if !walk_bases {
            break;
        }
        current = t.base_type();
    }
}

impl FerroPropertyRegistry {
    /// The property registry of the current thread.
    pub fn instance() -> &'static FerroPropertyRegistry {
        crate::ferro_thread_local! {
            static INSTANCE: &'static FerroPropertyRegistry = Box::leak(Box::default());
        }
        INSTANCE.with(|instance| *instance)
    }

    /// Gets every property known to the registry.
    #[cfg(test)]
    pub(crate) fn properties(&self) -> Vec<&'static FerroProperty> {
        self.inner.borrow().properties.values().copied().collect()
    }

    /// Unregisters the properties of the given types: removes the metadata
    /// every registered, attached and direct property holds for each type,
    /// and the property lists cached for it.
    ///
    /// Returns whether the types were unregistered. (The managed original
    /// returns false when unregistering throws; nothing fails here.)
    pub fn unregister_by_module(&self, types: impl IntoIterator<Item = &'static TypeInfo>) -> bool {
        for type_ in types {
            // The properties are collected first: removing metadata does not
            // call back into the registry, but the registry is not borrowed
            // while code of a property runs.
            let properties: Vec<&'static FerroProperty> = {
                let inner = self.inner.borrow();
                let registered = inner.registered.values().flat_map(|properties| properties.values().copied());
                let attached = inner.attached.values().flat_map(|properties| properties.values().copied());
                let direct = inner.direct.values().flat_map(|properties| {
                    properties.values().map(|property| {
                        let property: &'static dyn DirectPropertyDyn = *property;
                        property.as_property()
                    })
                });
                let properties: Vec<&'static FerroProperty> = registered.chain(attached).chain(direct).collect();
                properties
            };
            for property in properties {
                property.unregister(type_);
            }

            let mut inner = self.inner.borrow_mut();
            inner.registered_cache.remove(&key(type_));
            inner.attached_cache.remove(&key(type_));
            inner.direct_cache.remove(&key(type_));
            inner.inherited_cache.remove(&key(type_));
        }

        true
    }

    /// Whether a property of this name is registered on exactly `type_`, without running the
    /// static initialisation of the type, which the other look-ups do.
    #[cfg(test)]
    pub(crate) fn has_registered_name(&self, type_: &'static TypeInfo, name: &str) -> bool {
        self.inner.borrow().registered.get(&key(type_)).is_some_and(|props| props.values().any(|p| p.name() == name))
    }

    /// Gets all non-attached properties registered on a type (and its bases).
    pub fn get_registered(&self, type_: &'static TypeInfo) -> PropertyList {
        if let Some(result) = self.inner.borrow().registered_cache.get(&key(type_)) {
            return result.clone();
        }
        ensure_known(type_);
        let mut inner = self.inner.borrow_mut();
        let mut list = Vec::new();
        collect(&inner.registered, type_, true, &mut list);
        let result = Rc::new(list);
        inner.registered_cache.insert(key(type_), result.clone());
        result
    }

    /// Gets all attached properties registered on a type (and its bases).
    pub fn get_registered_attached(&self, type_: &'static TypeInfo) -> PropertyList {
        if let Some(result) = self.inner.borrow().attached_cache.get(&key(type_)) {
            return result.clone();
        }
        ensure_known(type_);
        let mut inner = self.inner.borrow_mut();
        let mut list = Vec::new();
        collect(&inner.attached, type_, true, &mut list);
        let result = Rc::new(list);
        inner.attached_cache.insert(key(type_), result.clone());
        result
    }

    /// Gets all direct properties registered on a type (and its bases).
    pub fn get_registered_direct(&self, type_: &'static TypeInfo) -> PropertyList {
        if let Some(result) = self.inner.borrow().direct_cache.get(&key(type_)) {
            return result.clone();
        }
        ensure_known(type_);
        let mut inner = self.inner.borrow_mut();
        let mut list: Vec<&'static FerroProperty> = Vec::new();
        let mut current = Some(type_);
        while let Some(t) = current {
            if let Some(props) = inner.direct.get(&key(t)) {
                for p in props.values() {
                    let p: &'static dyn DirectPropertyDyn = *p;
                    list.push(p.as_property());
                }
            }
            current = t.base_type();
        }
        let result = Rc::new(list);
        inner.direct_cache.insert(key(type_), result.clone());
        result
    }

    /// Gets all inherited properties registered on a type: registered and
    /// attached properties whose values are inherited.
    pub fn get_registered_inherited(&self, type_: &'static TypeInfo) -> PropertyList {
        if let Some(result) = self.inner.borrow().inherited_cache.get(&key(type_)) {
            return result.clone();
        }
        let registered = self.get_registered(type_);
        let attached = self.get_registered_attached(type_);
        let mut list: Vec<&'static FerroProperty> = Vec::new();
        for p in registered.iter().chain(attached.iter()) {
            if p.inherits() && !list.iter().any(|x| x.id() == p.id()) {
                list.push(p);
            }
        }
        let result = Rc::new(list);
        self.inner.borrow_mut().inherited_cache.insert(key(type_), result.clone());
        result
    }

    /// Gets the properties a type itself declares (registered with the type
    /// as owner: styled, direct, attached and added-owner properties), in
    /// declaration order, without those of its base types. With the tables of
    /// types this includes the properties the type registers on their first
    /// use, after the others.
    pub fn get_declared(&self, type_: &'static TypeInfo) -> Vec<&'static FerroProperty> {
        ensure_known(type_);
        let mut list = Vec::new();
        collect(&self.inner.borrow().registered, type_, false, &mut list);
        list
    }

    /// Gets all properties registered on an object's type.
    pub fn get_registered_for(&self, o: &FerroObject) -> PropertyList {
        self.get_registered(o.get_type())
    }

    /// Finds the direct property registered on the type of `o` that shares
    /// the identity of `property`.
    ///
    /// Panics if the property is not registered on the object's type.
    pub fn get_registered_direct_for<T: PropertyValue>(
        &self,
        o: &FerroObject,
        property: &'static DirectPropertyBase<T>,
    ) -> &'static DirectPropertyBase<T> {
        match self.find_registered_direct(o, property) {
            Some(registered) => registered,
            None => {
                direct_not_registered(property.owner(), property, o);
                property
            }
        }
    }

    /// Finds the direct property registered on the type of `o` that shares
    /// the identity of `property`.
    pub fn find_registered_direct<T: PropertyValue>(
        &self,
        o: &FerroObject,
        property: &'static DirectPropertyBase<T>,
    ) -> Option<&'static DirectPropertyBase<T>> {
        let object_type = o.get_type();
        if property.owner().is_assignable_from(object_type) {
            // Fast path: the property is owned by the object's class chain. A
            // more derived owner that re-registered it still takes priority.
            if std::ptr::eq(property.owner(), object_type) {
                return Some(property);
            }
        }
        self.direct_of(object_type, property.id())?.as_any().downcast_ref::<DirectPropertyBase<T>>()
    }

    /// The direct property with the identity `id` registered on `type_` or,
    /// failing that, on the nearest of its base classes.
    fn direct_of(&self, type_: &'static TypeInfo, id: u32) -> Option<&'static dyn DirectPropertyDyn> {
        let mut inner = self.inner.borrow_mut();
        if let Some(found) = inner.direct_for.get(&(key(type_), id)) {
            return *found;
        }
        let mut found = None;
        let mut current = Some(type_);
        while let Some(t) = current {
            if let Some(property) = inner.direct.get(&key(t)).and_then(|m| m.get(&id)) {
                found = Some(*property);
                break;
            }
            current = t.base_type();
        }
        inner.direct_for.insert((key(type_), id), found);
        found
    }

    /// Finds a registered property on a type by name.
    ///
    /// Panics if `name` contains a `.`: attached properties are not looked up
    /// through this method.
    pub fn find_registered(&self, type_: &'static TypeInfo, name: &str) -> Option<&'static FerroProperty> {
        if name.contains('.') {
            crate::refuse!(State, return None, "Attached properties not supported.");
        }
        self.get_registered(type_).iter().copied().find(|p| p.name() == name)
    }

    /// Finds a registered property on an object's type by name.
    pub fn find_registered_for(&self, o: &FerroObject, name: &str) -> Option<&'static FerroProperty> {
        self.find_registered(o.get_type(), name)
    }

    /// Finds a registered property by its ID.
    pub fn find_registered_by_id(&self, id: u32) -> Option<&'static FerroProperty> {
        self.inner.borrow().properties.get(&id).copied()
    }

    /// Checks whether a property is registered on a type (or its bases).
    pub fn is_registered(&self, type_: &'static TypeInfo, property: &FerroProperty) -> bool {
        let has = |list: PropertyList| list.iter().any(|p| p.id() == property.id());
        has(self.get_registered(type_)) || has(self.get_registered_attached(type_))
    }

    /// Checks whether a property is registered on an object's type.
    pub fn is_registered_for(&self, o: &FerroObject, property: &FerroProperty) -> bool {
        self.is_registered(o.get_type(), property)
    }

    /// Registers a property on a type.
    ///
    /// You won't usually want to call this method directly; use the
    /// `FerroProperty::register*` functions instead.
    pub fn register<P: Registrable>(&self, type_: &'static TypeInfo, property: &'static P) {
        self.register_core(type_, property.as_registered_property(), property.as_direct());
    }

    /// [`register`](Self::register) for a property of any kind (compiled
    /// once, not per property type).
    pub(crate) fn register_core(
        &self,
        type_: &'static TypeInfo,
        base: &'static FerroProperty,
        direct: Option<&'static dyn DirectPropertyDyn>,
    ) {
        let mut inner = self.inner.borrow_mut();
        inner.registered.entry(key(type_)).or_default().entry(base.id()).or_insert(base);
        if let Some(direct) = direct {
            inner.direct.entry(key(type_)).or_default().entry(base.id()).or_insert(direct);
            inner.direct_cache.clear();
            inner.direct_for.clear();
        }
        inner.properties.entry(base.id()).or_insert(base);
        inner.registered_cache.clear();
        inner.inherited_cache.clear();
    }

    /// Registers an attached property on a host type.
    pub fn register_attached<P: Registrable>(&self, type_: &'static TypeInfo, property: &'static P) {
        self.register_attached_core(type_, property.as_registered_property());
    }

    /// [`register_attached`](Self::register_attached) for a property of
    /// any value type (compiled once, not per property type).
    pub(crate) fn register_attached_core(&self, type_: &'static TypeInfo, base: &'static FerroProperty) {
        if !base.is_attached() {
            crate::refuse!(State, return, "Cannot register a non-attached property as attached.");
        }
        let mut inner = self.inner.borrow_mut();
        inner.attached.entry(key(type_)).or_default().entry(base.id()).or_insert(base);
        inner.properties.entry(base.id()).or_insert(base);
        inner.attached_cache.clear();
        inner.inherited_cache.clear();
    }
}

/// Property kinds that can be registered.
pub trait Registrable: 'static {
    #[doc(hidden)]
    fn as_registered_property(&'static self) -> &'static FerroProperty;
    #[doc(hidden)]
    #[allow(private_interfaces)]
    fn as_direct(&'static self) -> Option<&'static dyn DirectPropertyDyn> {
        None
    }
}

impl<T: crate::StyledValue> Registrable for crate::StyledProperty<T> {
    fn as_registered_property(&'static self) -> &'static FerroProperty {
        self
    }
}

impl<T: crate::StyledValue> Registrable for crate::AttachedProperty<T> {
    fn as_registered_property(&'static self) -> &'static FerroProperty {
        self
    }
}

impl<TOwner: crate::ObjectType, T: PropertyValue> Registrable for crate::DirectProperty<TOwner, T> {
    fn as_registered_property(&'static self) -> &'static FerroProperty {
        self
    }

    #[allow(private_interfaces)]
    fn as_direct(&'static self) -> Option<&'static dyn DirectPropertyDyn> {
        let base: &'static DirectPropertyBase<T> = self;
        Some(base)
    }
}
