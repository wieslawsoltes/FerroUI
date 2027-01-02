use super::resource_key::ResourceKeyBuildHasher;
use super::{
    resource_provider_ptr_eq, DeferredResourceGroup, IDeferredContent, IResourceDictionary, IResourceNode, IResourceProvider,
    IThemeVariantProvider, ResourceHostRef, ResourceKey, ResourceProvider, ResourceProviderImpl, ResourceValue,
    ResourcesChangedEventArgs,
};
use crate::collections::{FerroDictionary, FerroList, NotifyCollectionChangedAction, NotifyCollectionChangedEventArgs, ResetBehavior};
use crate::metadata::IServiceProvider;
use crate::reactive::IDisposable;
use crate::styling::ThemeVariant;
use crate::{ferro_class, instantiate, BoxedValue, FerroObject, FerroObjectImpl, ObjectType, Ref, Upcast};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

/// A resource that is being built, on the stack of its build, with the one around it: the list of them needs no block.
struct BeingBuilt {
    dictionary: *const ResourceDictionary,
    key: *const ResourceKey,
    around: *const BeingBuilt,
}

crate::ferro_thread_local! {
    /// The innermost resource that is being built, of all dictionaries.
    static BEING_BUILT: Cell<*const BeingBuilt> = const { Cell::new(std::ptr::null()) };
}

#[derive(Clone)]
enum ResourceItem {
    Value(ResourceValue),
    Deferred(Rc<dyn IDeferredContent>),
    NotSharedDeferred(Rc<dyn IDeferredContent>),
    IndexedDeferred(Rc<DeferredResourceGroup>, usize),
}

#[cfg(test)]
#[test]
fn indexed_resources_do_not_increase_dictionary_entry_size() {
    assert_eq!(std::mem::size_of::<ResourceItem>(), 3 * std::mem::size_of::<usize>());
}

#[cfg(test)]
#[test]
fn deferred_source_destruction_can_reenter_dictionary_after_realization() {
    use super::{DeferredContentFailed, IDeferredResourceGroup};
    use crate::WeakRef;
    use std::cell::Cell;
    struct Source {
        owner: WeakRef<ResourceDictionary>,
        drops: Rc<Cell<usize>>,
        builds: Rc<Cell<usize>>,
    }
    impl Drop for Source {
        fn drop(&mut self) {
            assert_eq!(self.owner.upgrade().unwrap().count(), 1);
            self.drops.set(self.drops.get() + 1);
        }
    }
    impl IDeferredContent for Source {
        fn build(&self, _: Option<&Rc<dyn IServiceProvider>>) -> Option<BoxedValue> {
            self.builds.set(self.builds.get() + 1);
            Some(Rc::new(42_i32))
        }
    }
    impl IDeferredResourceGroup for Source {
        fn try_build(&self, _: usize, provider: Option<&Rc<dyn IServiceProvider>>) -> Result<Option<BoxedValue>, DeferredContentFailed> {
            Ok(self.build(provider))
        }
    }
    for indexed in [false, true] {
        let dictionary = ResourceDictionary::new();
        let drops = Rc::new(Cell::new(0));
        let builds = Rc::new(Cell::new(0));
        let source = Rc::new(Source { owner: dictionary.downgrade(), drops: drops.clone(), builds: builds.clone() });
        if indexed {
            dictionary.add_indexed_deferred(ResourceKey::from("Key"), DeferredResourceGroup::new(source), 0);
        } else {
            dictionary.add_deferred("Key", source);
        }
        assert_eq!(builds.get(), 0);
        let value = dictionary.try_get_value(&ResourceKey::from("Key")).unwrap().unwrap();
        assert_eq!(*value.downcast_ref::<i32>().unwrap(), 42);
        assert!(Rc::ptr_eq(&value, &dictionary.try_get_value(&ResourceKey::from("Key")).unwrap().unwrap()));
        assert_eq!(builds.get(), 1);
        assert_eq!(drops.get(), 1);
    }
}

#[cfg(test)]
#[test]
fn indexed_group_is_told_of_a_realized_row_and_not_of_a_failed_build() {
    use super::{DeferredContentFailed, IDeferredResourceGroup};
    use std::cell::Cell;
    #[derive(Default)]
    struct Source {
        fail: Cell<bool>,
        builds: Cell<usize>,
        released: RefCell<Vec<usize>>,
    }
    impl IDeferredResourceGroup for Source {
        fn try_build(&self, index: usize, _: Option<&Rc<dyn IServiceProvider>>) -> Result<Option<BoxedValue>, DeferredContentFailed> {
            self.builds.set(self.builds.get() + 1);
            if self.fail.get() {
                return Err(DeferredContentFailed);
            }
            Ok(Some(Rc::new(index as i32)))
        }
        fn release(&self, index: usize) {
            self.released.borrow_mut().push(index);
        }
    }
    // A development build with hot reload keeps every row buildable: a reload can restore a
    // saved deferred entry.
    let told = |rows: &[usize]| if cfg!(all(debug_assertions, feature = "hot-reload")) { Vec::new() } else { rows.to_vec() };
    let dictionary = ResourceDictionary::new();
    let source = Rc::new(Source::default());
    let group = DeferredResourceGroup::new(source.clone());
    for (index, key) in ["First", "Second", "Third"].into_iter().enumerate() {
        dictionary.add_indexed_deferred(ResourceKey::from(key), group.clone(), index);
    }
    drop(group);

    source.fail.set(true);
    assert!(dictionary.try_get_value(&ResourceKey::from("Second")).is_none());
    assert!(dictionary.contains_deferred_key(&ResourceKey::from("Second")));
    assert!(source.released.borrow().is_empty());

    source.fail.set(false);
    let value = dictionary.try_get_value(&ResourceKey::from("Second")).unwrap().unwrap();
    assert_eq!(*value.downcast_ref::<i32>().unwrap(), 1);
    assert_eq!(*source.released.borrow(), told(&[1]));
    // The value is cached: the row is neither built nor released again.
    assert!(Rc::ptr_eq(&value, &dictionary.try_get_value(&ResourceKey::from("Second")).unwrap().unwrap()));
    assert_eq!(source.builds.get(), 2);
    assert_eq!(*source.released.borrow(), told(&[1]));

    // The other rows keep their indices.
    assert!(dictionary.contains_deferred_key(&ResourceKey::from("First")));
    let third = dictionary.try_get_value(&ResourceKey::from("Third")).unwrap().unwrap();
    assert_eq!(*third.downcast_ref::<i32>().unwrap(), 2);
    assert_eq!(*source.released.borrow(), told(&[1, 2]));
}

struct DeferredItem<F: Fn(Option<&Rc<dyn IServiceProvider>>) -> Option<BoxedValue>>(F);

impl<F: Fn(Option<&Rc<dyn IServiceProvider>>) -> Option<BoxedValue>> IDeferredContent for DeferredItem<F> {
    fn build(&self, service_provider: Option<&Rc<dyn IServiceProvider>>) -> Option<BoxedValue> {
        (self.0)(service_provider)
    }
}

/// An indexed dictionary of resources.
#[repr(C)]
pub struct ResourceDictionary {
    base: ResourceProvider,
    inner: RefCell<HashMap<ResourceKey, ResourceItem, ResourceKeyBuildHasher>>,
    merged_dictionaries: OnceCell<FerroList<Rc<dyn IResourceProvider>>>,
    theme_dictionaries: OnceCell<FerroDictionary<ThemeVariant, Rc<dyn IThemeVariantProvider>>>,
    key: RefCell<Option<ThemeVariant>>,
    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    writes: RefCell<HashMap<ResourceKey, u64, ResourceKeyBuildHasher>>,
    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    next_write: std::cell::Cell<u64>,
}

#[cfg(all(debug_assertions, feature = "hot-reload"))]
#[path = "resource_dictionary_reload.rs"]
mod reload;
#[cfg(all(debug_assertions, feature = "hot-reload"))]
pub use reload::{ResourceDictionaryChange, ResourceDictionaryOwnership};

ferro_class!(ResourceDictionary: ResourceProvider);
crate::ferro_class_info!(ResourceDictionary {
    new: ResourceDictionary::new,
    interfaces: [Rc<dyn IResourceProvider>, Rc<dyn IResourceDictionary>, Rc<dyn IThemeVariantProvider>],
});

#[crate::ferro_override]
impl FerroObjectImpl for ResourceDictionary {}

#[crate::ferro_override]
impl ResourceProviderImpl for ResourceDictionary {
    fn has_resources(this: &Self) -> bool {
        if !this.inner.borrow().is_empty() {
            return true;
        }
        if this.theme_dictionaries.get().is_some() {
            if this
                .theme_dictionaries_snapshot()
                .iter()
                .any(|(_, provider)| provider.has_resources())
            {
                return true;
            }
        }
        if let Some(merged) = this.merged_dictionaries.get() {
            if !merged.is_empty() {
                return merged.snapshot().iter().any(|i| i.has_resources());
            }
        }
        false
    }

    fn try_get_resource(this: &Self, key: &ResourceKey, theme: Option<&ThemeVariant>) -> Option<ResourceValue> {
        if let Some(value) = this.try_get_value(key) {
            return Some(value);
        }

        if this.theme_dictionaries.get().is_some() {
            if let Some(theme) = theme {
                if *theme != ThemeVariant::default() {
                    if let Some(provider) = this.theme_dictionary(theme) {
                        if let Some(value) = super::resource_preview::lookup(&*provider, key, Some(theme)) {
                            return Some(value);
                        }
                    }

                    let mut theme_inherit = theme.inherit_variant();
                    while let Some(inherit) = theme_inherit {
                        if let Some(provider) = this.theme_dictionary(&inherit) {
                            if let Some(value) = super::resource_preview::lookup(&*provider, key, Some(theme)) {
                                return Some(value);
                            }
                        }
                        theme_inherit = inherit.inherit_variant();
                    }
                }
            }

            if let Some(provider) = this.theme_dictionary(&ThemeVariant::default()) {
                if let Some(value) = super::resource_preview::lookup(&*provider, key, theme) {
                    return Some(value);
                }
            }
        }

        if let Some(merged) = this.merged_dictionaries.get() {
            if !merged.is_empty() {
                for provider in merged.snapshot().iter().rev() {
                    if let Some(value) = super::resource_preview::lookup(&**provider, key, theme) {
                        return Some(value);
                    }
                }
            }
        }

        None
    }

    fn resource_key_variance(this: &Self, key: &ResourceKey) -> (bool, bool) {
        ResourceDictionary::resource_key_variance(this, key)
    }

    fn on_add_owner(this: &Self, owner: &ResourceHostRef) {
        let mut has_resources = !this.inner.borrow().is_empty();

        if let Some(merged) = this.merged_dictionaries.get() {
            for i in merged.snapshot().iter() {
                i.add_owner(owner);
                has_resources |= i.has_resources();
            }
        }

        for (_, i) in this.theme_dictionaries_snapshot() {
            i.add_owner(owner);
            has_resources |= i.has_resources();
        }

        if has_resources {
            owner.notify_hosted_resources_changed(ResourcesChangedEventArgs::create());
        }
    }

    fn on_remove_owner(this: &Self, owner: &ResourceHostRef) {
        let mut has_resources = !this.inner.borrow().is_empty();

        if let Some(merged) = this.merged_dictionaries.get() {
            for i in merged.snapshot().iter() {
                i.remove_owner(owner);
                has_resources |= i.has_resources();
            }
        }

        for (_, i) in this.theme_dictionaries_snapshot() {
            i.remove_owner(owner);
            has_resources |= i.has_resources();
        }

        if has_resources {
            owner.notify_hosted_resources_changed(ResourcesChangedEventArgs::create());
        }
    }
}

impl ResourceDictionary {
    fn construct_from(base: ResourceProvider) -> Self {
        Self {
            base,
            inner: RefCell::new(HashMap::default()),
            merged_dictionaries: OnceCell::new(),
            theme_dictionaries: OnceCell::new(),
            key: RefCell::new(None),
            #[cfg(all(debug_assertions, feature = "hot-reload"))]
            writes: RefCell::new(HashMap::default()),
            #[cfg(all(debug_assertions, feature = "hot-reload"))]
            next_write: std::cell::Cell::new(0),
        }
    }

    /// Creates the class data; see [`FerroObject::construct`].
    pub fn construct() -> Self {
        Self::construct_from(ResourceProvider::construct())
    }

    /// Creates the class data of a dictionary that belongs to `owner`.
    pub fn construct_with_owner(owner: &ResourceHostRef) -> Self {
        Self::construct_from(ResourceProvider::construct_with_owner(owner))
    }

    /// Creates an empty resource dictionary.
    pub fn new() -> Ref<Self> {
        instantiate(Self::construct())
    }

    /// Creates an empty resource dictionary that belongs to `owner`.
    pub fn with_owner(owner: impl Into<ResourceHostRef>) -> Ref<Self> {
        instantiate(Self::construct_with_owner(&owner.into()))
    }

    /// The number of resources in the dictionary itself.
    pub fn count(&self) -> usize {
        self.inner.borrow().len()
    }

    /// Gets a resource of the dictionary itself; `None` (a null value) if the
    /// key is not present.
    pub fn get(&self, key: &ResourceKey) -> ResourceValue {
        self.try_get_value(key).flatten()
    }

    pub(crate) fn provider_contains_implicit_theme(provider: &dyn IResourceProvider) -> bool {
        if let Some(dict) = provider
            .as_object()
            .and_then(|obj| obj.downcast_ref::<ResourceDictionary>())
        {
            return dict.contains_implicit_theme();
        }
        if let Some(dict) = provider.resource_dictionary() {
            if let Some(rd) = dict
                .as_object()
                .and_then(|obj| obj.downcast_ref::<ResourceDictionary>())
            {
                return rd.contains_implicit_theme();
            }
        }
        false
    }

    /// Whether this dictionary (or its theme/merged dictionaries) holds a `ControlTheme`
    /// or type-keyed implicit theme entry.
    #[doc(hidden)]
    pub fn contains_implicit_theme(&self) -> bool {
        let has_own = self.inner.borrow().iter().any(|(k, item)| {
            matches!(k, ResourceKey::Type(_))
                || matches!(
                    item,
                    ResourceItem::Value(Some(v))
                        if v.downcast_ref::<Ref<crate::styling::ControlTheme>>().is_some()
                )
        });
        if has_own {
            return true;
        }
        if self.theme_dictionaries.get().is_some() {
            for (_, provider) in self.theme_dictionaries_snapshot() {
                if Self::provider_contains_implicit_theme(&*provider) {
                    return true;
                }
            }
        }
        if let Some(merged) = self.merged_dictionaries.get() {
            for provider in merged.snapshot().iter() {
                if Self::provider_contains_implicit_theme(&**provider) {
                    return true;
                }
            }
        }
        false
    }

    /// Adds or replaces a resource.
    pub fn set(&self, key: impl Into<ResourceKey>, value: ResourceValue) {
        let key = key.into();
        self.record_write(&key);
        self.inner.borrow_mut().insert(key, ResourceItem::Value(value));
        self.raise_resources_changed();
    }

    /// The keys of the resources in the dictionary itself.
    pub fn keys(&self) -> Vec<ResourceKey> {
        self.inner.borrow().keys().cloned().collect()
    }

    /// The child resource dictionaries.
    ///
    /// The list is returned by handle: clones refer to the same list.
    pub fn merged_dictionaries(&self) -> FerroList<Rc<dyn IResourceProvider>> {
        self.merged_dictionaries_ref().clone()
    }

    fn merged_dictionaries_ref(&self) -> &FerroList<Rc<dyn IResourceProvider>> {
        self.merged_dictionaries.get_or_init(|| {
            let list = FerroList::new();
            list.set_reset_behavior(ResetBehavior::Remove);
            let weak = self.to_ref().downgrade();
            list.add_collection_changed(Rc::new(
                move |e: &NotifyCollectionChangedEventArgs<'_, Rc<dyn IResourceProvider>>| {
                    let Some(this) = weak.upgrade() else { return };
                    let added = |items: &[Rc<dyn IResourceProvider>]| {
                        for x in items {
                            if let Some(owner) = this.owner() {
                                x.add_owner(&owner);
                            }
                        }
                    };
                    let removed = |items: &[Rc<dyn IResourceProvider>]| {
                        for x in items {
                            if let Some(owner) = this.owner() {
                                x.remove_owner(&owner);
                            }
                        }
                    };
                    match e.action {
                        NotifyCollectionChangedAction::Add => added(e.new_items),
                        NotifyCollectionChangedAction::Remove => removed(e.old_items),
                        NotifyCollectionChangedAction::Replace => {
                            removed(e.old_items);
                            added(e.new_items);
                        }
                        NotifyCollectionChangedAction::Reset => crate::refuse!(NotSupported, (), "Dictionary reset not supported"),
                        NotifyCollectionChangedAction::Move => {}
                    }
                },
            ));
            list
        })
    }

    /// Adds a child resource dictionary.
    pub fn add_merged_dictionary(&self, provider: impl Into<Rc<dyn IResourceProvider>>) {
        self.merged_dictionaries().add(provider.into());
    }

    /// Removes a child resource dictionary. Returns whether it was present.
    pub fn remove_merged_dictionary(&self, provider: &Rc<dyn IResourceProvider>) -> bool {
        let list = self.merged_dictionaries();
        let index = list.snapshot().iter().position(|p| resource_provider_ptr_eq(p, provider));
        match index {
            Some(index) => {
                list.remove_at(index);
                true
            }
            None => false,
        }
    }

    /// The resource providers used for specific theme variants.
    ///
    /// The dictionary is returned by handle: clones refer to the same
    /// dictionary. A provider added to it gets the owner of this dictionary;
    /// a removed one loses it.
    pub fn theme_dictionaries(&self) -> FerroDictionary<ThemeVariant, Rc<dyn IThemeVariantProvider>> {
        self.theme_dictionaries
            .get_or_init(|| {
                let dictionary = FerroDictionary::with_capacity(2);
                let weak = self.to_ref().downgrade();
                dictionary.add_collection_changed(Rc::new(
                    move |e: &NotifyCollectionChangedEventArgs<'_, (ThemeVariant, Rc<dyn IThemeVariantProvider>)>| {
                        let Some(this) = weak.upgrade() else { return };
                        let added = |items: &[(ThemeVariant, Rc<dyn IThemeVariantProvider>)]| {
                            for (_, x) in items {
                                if let Some(owner) = this.owner() {
                                    x.add_owner(&owner);
                                }
                            }
                        };
                        let removed = |items: &[(ThemeVariant, Rc<dyn IThemeVariantProvider>)]| {
                            for (_, x) in items {
                                if let Some(owner) = this.owner() {
                                    x.remove_owner(&owner);
                                }
                            }
                        };
                        match e.action {
                            NotifyCollectionChangedAction::Add => added(e.new_items),
                            NotifyCollectionChangedAction::Remove => removed(e.old_items),
                            NotifyCollectionChangedAction::Replace | NotifyCollectionChangedAction::Move => {
                                removed(e.old_items);
                                added(e.new_items);
                            }
                            NotifyCollectionChangedAction::Reset => crate::refuse!(NotSupported, (), "Dictionary reset not supported"),
                        }
                    },
                ));
                dictionary
            })
            .clone()
    }

    /// A snapshot of the resource providers used for specific theme variants.
    pub fn theme_dictionaries_snapshot(&self) -> Vec<(ThemeVariant, Rc<dyn IThemeVariantProvider>)> {
        match self.theme_dictionaries.get() {
            Some(dictionaries) if !dictionaries.is_empty() => dictionaries.to_vec(),
            _ => Vec::new(),
        }
    }

    /// The resource provider used for the given theme variant.
    #[inline]
    pub fn theme_dictionary(&self, variant: &ThemeVariant) -> Option<Rc<dyn IThemeVariantProvider>> {
        self.theme_dictionaries.get().and_then(|d| d.try_get_value(variant))
    }

    /// Adds a resource provider for a theme variant. Panics if the variant
    /// already has one.
    pub fn add_theme_dictionary(&self, variant: ThemeVariant, provider: impl Into<Rc<dyn IThemeVariantProvider>>) {
        self.theme_dictionaries().add(variant, provider.into());
    }

    /// Adds or replaces the resource provider of a theme variant.
    pub fn set_theme_dictionary(&self, variant: ThemeVariant, provider: impl Into<Rc<dyn IThemeVariantProvider>>) {
        self.theme_dictionaries().set(variant, provider.into());
    }

    /// Removes the resource provider of a theme variant. Returns whether it
    /// was present.
    pub fn remove_theme_dictionary(&self, variant: &ThemeVariant) -> bool {
        self.theme_dictionaries.get().is_some_and(|d| d.remove(variant))
    }

    /// The key that is used in the theme dictionaries of the containing
    /// resource dictionary.
    pub fn key(&self) -> Option<ThemeVariant> {
        self.key.borrow().clone()
    }

    pub fn set_key(&self, value: Option<ThemeVariant>) {
        *self.key.borrow_mut() = value;
    }

    /// Adds a resource. Panics if the key is already present.
    pub fn add(&self, key: impl Into<ResourceKey>, value: ResourceValue) {
        self.add_item(key.into(), ResourceItem::Value(value));
    }

    /// Adds a resource value. Panics if the key is already present.
    pub fn add_value<T: PartialEq + 'static>(&self, key: impl Into<ResourceKey>, value: T) {
        self.add(key, Some(Rc::new(value)));
    }

    fn add_item(&self, key: ResourceKey, item: ResourceItem) {
        {
            let mut inner = self.inner.borrow_mut();
            if inner.contains_key(&key) {
                crate::refuse!(Argument, return, "An item with the same key has already been added. Key: {key}");
            }
            self.record_write(&key);
            inner.insert(key, item);
        }
        self.raise_resources_changed();
    }

    /// Adds a resource that is created by `factory` the first time it is
    /// requested.
    pub fn add_deferred_fn(
        &self,
        key: impl Into<ResourceKey>,
        factory: impl Fn(Option<&Rc<dyn IServiceProvider>>) -> Option<BoxedValue> + 'static,
    ) {
        self.add_item(key.into(), ResourceItem::Deferred(Rc::new(DeferredItem(factory))));
    }

    /// Adds a resource that is built from `deferred_content` the first time
    /// it is requested.
    pub fn add_deferred(&self, key: impl Into<ResourceKey>, deferred_content: Rc<dyn IDeferredContent>) {
        self.add_item(key.into(), ResourceItem::Deferred(deferred_content));
    }

    /// Adds one shared, lazy resource described by an index in a compiled group.
    /// The entry is self-contained so dictionary snapshots and transfers retain
    /// its source; realization is not an application write.
    #[doc(hidden)]
    pub fn add_indexed_deferred(&self, key: ResourceKey, group: Rc<DeferredResourceGroup>, index: usize) {
        self.add_item(key, ResourceItem::IndexedDeferred(group, index));
    }

    /// Adds a resource that is built from `deferred_content` every time it is
    /// requested.
    pub fn add_not_shared_deferred(&self, key: impl Into<ResourceKey>, deferred_content: Rc<dyn IDeferredContent>) {
        self.add_item(key.into(), ResourceItem::NotSharedDeferred(deferred_content));
    }

    /// Adds or replaces multiple resources, raising a single notification.
    pub fn set_items(&self, values: impl IntoIterator<Item = (ResourceKey, ResourceValue)>) {
        {
            let mut inner = self.inner.borrow_mut();
            for (key, value) in values {
                self.record_write(&key);
                inner.insert(key, ResourceItem::Value(value));
            }
        }
        self.raise_resources_changed();
    }

    /// Removes all resources of the dictionary itself.
    pub fn clear(&self) {
        let cleared = {
            let mut inner = self.inner.borrow_mut();
            if inner.is_empty() {
                false
            } else {
                inner.clear();
                #[cfg(all(debug_assertions, feature = "hot-reload"))]
                self.writes.borrow_mut().clear();
                true
            }
        };
        if cleared {
            self.raise_resources_changed();
        }
    }

    /// Whether the dictionary itself contains the key.
    pub fn contains_key(&self, key: &ResourceKey) -> bool {
        self.inner.borrow().contains_key(key)
    }

    /// Removes a resource. Returns whether it was present.
    pub fn remove(&self, key: &ResourceKey) -> bool {
        let removed = self.inner.borrow_mut().remove(key).is_some();
        if removed {
            #[cfg(all(debug_assertions, feature = "hot-reload"))]
            self.writes.borrow_mut().remove(key);
            self.raise_resources_changed();
        }
        removed
    }

    /// Returns `(contains_key, may_vary_by_theme)` for `key` without materializing deferred items.
    #[doc(hidden)]
    pub fn resource_key_variance(&self, key: &ResourceKey) -> (bool, bool) {
        if self.inner.borrow().contains_key(key) {
            return (true, false);
        }
        if self.theme_dictionaries.get().is_some() {
            for (_, provider) in self.theme_dictionaries_snapshot() {
                if super::resource_preview::resource_key_variance(&*provider, key).0 {
                    return (true, true);
                }
            }
        }
        if let Some(merged) = self.merged_dictionaries.get() {
            if !merged.is_empty() {
                for provider in merged.snapshot().iter().rev() {
                    let (contains, varies) = super::resource_preview::resource_key_variance(&**provider, key);
                    if varies {
                        return (true, true);
                    }
                    if contains {
                        return (true, false);
                    }
                }
            }
        }
        (false, false)
    }

    /// Whether `key`'s presence or value in this dictionary can vary across `ThemeVariant`s
    /// without `ResourcesChanged`. Does not materialize deferred resources.
    #[doc(hidden)]
    pub fn may_vary_by_theme(&self, key: &ResourceKey) -> bool {
        self.resource_key_variance(key).1
    }

    #[doc(hidden)]
    pub fn try_get_resource_with_variance(
        &self,
        key: &ResourceKey,
        theme: Option<&ThemeVariant>,
    ) -> Option<(ResourceValue, bool)> {
        if let Some(value) = self.try_get_value(key) {
            return Some((value, true));
        }

        let mut saw_theme_key = false;
        if self.theme_dictionaries.get().is_some() {
            if let Some(theme) = theme {
                if *theme != ThemeVariant::default() {
                    if let Some(provider) = self.theme_dictionary(theme) {
                        if let Some(value) = super::resource_preview::lookup(&*provider, key, Some(theme)) {
                            return Some((value, false));
                        }
                    }

                    let mut theme_inherit = theme.inherit_variant();
                    while let Some(inherit) = theme_inherit {
                        if let Some(provider) = self.theme_dictionary(&inherit) {
                            if let Some(value) = super::resource_preview::lookup(&*provider, key, Some(theme)) {
                                return Some((value, false));
                            }
                        }
                        theme_inherit = inherit.inherit_variant();
                    }
                }
            }

            if let Some(provider) = self.theme_dictionary(&ThemeVariant::default()) {
                if let Some(value) = super::resource_preview::lookup(&*provider, key, theme) {
                    return Some((value, false));
                }
            }

            // Check whether any other variant dictionary defines `key` WITHOUT materializing
            // deferred entries: if so, switching to that variant would shadow merged dictionaries.
            for (variant, provider) in self.theme_dictionaries_snapshot() {
                if theme != Some(&variant) && variant != ThemeVariant::default() {
                    if super::resource_preview::resource_key_variance(&*provider, key).0 {
                        saw_theme_key = true;
                        break;
                    }
                }
            }
        }

        if let Some(merged) = self.merged_dictionaries.get() {
            if !merged.is_empty() {
                let mut saw_theme_provider = saw_theme_key;
                for provider in merged.snapshot().iter().rev() {
                    if let Some((value, inv)) = super::resource_preview::lookup_with_variance(&**provider, key, theme) {
                        return Some((value, inv && !saw_theme_provider));
                    }
                    if !saw_theme_provider && super::resource_preview::resource_key_variance(&**provider, key).1 {
                        saw_theme_provider = true;
                    }
                }
            }
        }

        None
    }

    pub fn try_get_value(&self, key: &ResourceKey) -> Option<ResourceValue> {
        let item = self.inner.borrow().get(key).cloned()?;
        let item = match item {
            ResourceItem::Value(value) => return Some(value),
            item => item,
        };
        let shared = !matches!(&item, ResourceItem::NotSharedDeferred(_));

        // A build that failed reported its error itself (to the error scope of a load, #567):
        // the resource is then not found here, and stays deferred.
        // Retain the source through replacement.
        // Its destructor may reenter the dictionary; it must not run while the
        // map is mutably borrowed by insert.
        let Some(value) = self.build(key, &item) else {
            // The next question builds again, or finds what is built now.
            super::shared_lookups::is_made_anew();
            return None;
        };
        if !shared {
            super::shared_lookups::is_made_anew();
        } else {
            self.inner.borrow_mut().insert(key.clone(), ResourceItem::Value(value.clone()));
            // The entry holds the value now: the group can let go of what it kept for this row.
            // A development reload can restore a saved deferred entry, so the row stays
            // buildable there.
            #[cfg(not(all(debug_assertions, feature = "hot-reload")))]
            if let ResourceItem::IndexedDeferred(group, index) = &item {
                group.0.release(*index);
            }
        }
        Some(value)
    }

    /// The value of a resource that is not built yet; `None` if its build failed, or if it is what asks for it.
    ///
    /// A resource is not there while it is built: one that is defined again from the one above it finds that one.
    /// Deviation (DEVIATIONS.md, Styling): upstream remembers only the last key of the dictionary, so resources that name
    /// each other build each other without end.
    fn build(&self, key: &ResourceKey, item: &ResourceItem) -> Option<ResourceValue> {
        /// Takes the resource away again, also where its build panics.
        struct Ends(*const BeingBuilt);
        impl Drop for Ends {
            fn drop(&mut self) {
                BEING_BUILT.set(self.0);
            }
        }

        let around = BEING_BUILT.get();
        let mut next = around;
        // SAFETY: an entry and its key lie on the stack of a build that has not ended, which takes the entry away first.
        while let Some(one) = unsafe { next.as_ref() } {
            if std::ptr::eq(one.dictionary, self) && unsafe { &*one.key } == key {
                return None;
            }
            next = one.around;
        }
        let own = BeingBuilt { dictionary: self, key, around };
        let _ends = Ends(around);
        BEING_BUILT.set(&own);
        match item {
            ResourceItem::Deferred(deferred) | ResourceItem::NotSharedDeferred(deferred) => deferred.try_build(None),
            ResourceItem::IndexedDeferred(group, index) => group.0.try_build(*index, None),
            ResourceItem::Value(_) => unreachable!(),
        }
        .ok()
    }

    /// Ensures that the dictionary can hold up to `capacity` resources
    /// without further expansion of its backing storage.
    pub fn ensure_capacity(&self, capacity: usize) {
        let mut inner = self.inner.borrow_mut();
        let additional = capacity.saturating_sub(inner.len());
        inner.reserve(additional);
    }

    /// Whether the key is present and its resource has not been built yet.
    pub fn contains_deferred_key(&self, key: &ResourceKey) -> bool {
        matches!(
            self.inner.borrow().get(key),
            Some(ResourceItem::Deferred(_) | ResourceItem::NotSharedDeferred(_) | ResourceItem::IndexedDeferred(_, _))
        )
    }

    #[inline]
    fn record_write(&self, key: &ResourceKey) {
        #[cfg(all(debug_assertions, feature = "hot-reload"))]
        {
            let version = self.next_write.get().checked_add(1).expect("resource write version overflow");
            self.next_write.set(version);
            self.writes.borrow_mut().insert(key.clone(), version);
        }
        #[cfg(not(all(debug_assertions, feature = "hot-reload")))]
        let _ = key;
    }
}

/// The interfaces of a resource dictionary object.
struct ResourceDictionaryHandle(Ref<ResourceDictionary>);

impl IResourceNode for ResourceDictionaryHandle {
    fn reference_id(&self) -> *const () {
        let object: &FerroObject = (*self.0).upcast();
        object as *const FerroObject as *const ()
    }

    fn has_resources(&self) -> bool {
        self.0.has_resources()
    }

    fn try_get_resource(&self, key: &ResourceKey, theme: Option<&ThemeVariant>) -> Option<ResourceValue> {
        self.0.try_get_resource(key, theme)
    }

    fn resource_key_variance(&self, key: (&ResourceKey,)) -> (bool, bool) {
        self.0.resource_key_variance(key.0)
    }

    fn try_get_resource_with_variance(
        &self,
        key: &ResourceKey,
        theme: Option<&ThemeVariant>,
    ) -> Option<(ResourceValue, bool)> {
        self.0.try_get_resource_with_variance(key, theme)
    }
}

/// The dictionary that `object`, the object of a resource provider, is
/// (`IResourceProvider::resource_dictionary`): one function for every provider.
#[inline(never)]
pub(crate) fn dictionary_of_object(object: Option<&FerroObject>) -> Option<Rc<dyn IResourceDictionary>> {
    object.and_then(|object| object.to_ref().cast::<ResourceDictionary>()).map(Into::into)
}

impl IResourceProvider for ResourceDictionaryHandle {
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }

    fn as_resource_dictionary(&self) -> Option<&dyn IResourceDictionary> {
        Some(self)
    }

    fn owner(&self) -> Option<ResourceHostRef> {
        self.0.owner()
    }

    fn owner_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.0.subscribe_owner_changed(handler)
    }

    fn add_owner(&self, owner: &ResourceHostRef) {
        self.0.add_owner(owner)
    }

    fn remove_owner(&self, owner: &ResourceHostRef) {
        self.0.remove_owner(owner)
    }

    fn as_object(&self) -> Option<&FerroObject> {
        Some((*self.0).upcast())
    }
}

impl IThemeVariantProvider for ResourceDictionaryHandle {
    fn key(&self) -> Option<ThemeVariant> {
        self.0.key()
    }

    fn set_key(&self, value: Option<ThemeVariant>) {
        self.0.set_key(value)
    }
}

impl IResourceDictionary for ResourceDictionaryHandle {
    fn merged_dictionaries(&self) -> FerroList<Rc<dyn IResourceProvider>> {
        self.0.merged_dictionaries()
    }

    fn merged_dictionaries_snapshot(&self) -> Rc<Vec<Rc<dyn IResourceProvider>>> {
        self.0.merged_dictionaries().snapshot()
    }

    fn theme_dictionaries_snapshot(&self) -> Vec<(ThemeVariant, Rc<dyn IThemeVariantProvider>)> {
        self.0.theme_dictionaries_snapshot()
    }

    fn count(&self) -> usize {
        self.0.count()
    }

    fn add(&self, key: ResourceKey, value: ResourceValue) {
        self.0.add(key, value)
    }

    fn set(&self, key: ResourceKey, value: ResourceValue) {
        self.0.set(key, value)
    }

    fn contains_key(&self, key: &ResourceKey) -> bool {
        self.0.contains_key(key)
    }

    fn remove(&self, key: &ResourceKey) -> bool {
        self.0.remove(key)
    }

    fn try_get_value(&self, key: &ResourceKey) -> Option<ResourceValue> {
        self.0.try_get_value(key)
    }

    fn clear(&self) {
        self.0.clear()
    }
}

impl<T: ObjectType + Upcast<ResourceDictionary>> From<Ref<T>> for Rc<dyn IThemeVariantProvider> {
    fn from(value: Ref<T>) -> Self {
        Rc::new(ResourceDictionaryHandle(value.upcast()))
    }
}

impl<T: ObjectType + Upcast<ResourceDictionary>> From<&Ref<T>> for Rc<dyn IThemeVariantProvider> {
    fn from(value: &Ref<T>) -> Self {
        Rc::new(ResourceDictionaryHandle(value.clone().upcast()))
    }
}

impl<T: ObjectType + Upcast<ResourceDictionary>> From<Ref<T>> for Rc<dyn IResourceDictionary> {
    fn from(value: Ref<T>) -> Self {
        Rc::new(ResourceDictionaryHandle(value.upcast()))
    }
}
