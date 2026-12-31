// Copyright (c) Microsoft Corporation. All rights reserved.
// Licensed under the MIT License. See LICENSE in the project root for license information.

use super::element_factory::ElementFactoryError;
use ferroui_controls::templates::IDataTemplate;
use ferroui_controls::{Control, Panel};
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_properties, instantiate, AttachedProperty, FerroObject,
    FerroObjectImpl, FerroProperty, Ref, WeakRef,
};
use rustc_hash::FxHashMap;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

const MAX_POOLED_PER_KEY: usize = 64;

#[derive(Clone)]
struct OriginTemplate(Rc<OriginTemplateData>);

ferroui_base::styled_value!(shared OriginTemplate);
struct OriginTemplateData {
    weak: Weak<dyn IDataTemplate>,
    retained: RefCell<Option<Rc<dyn IDataTemplate>>>,
}
impl PartialEq for OriginTemplate {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

struct ElementInfo {
    element: Ref<Control>,
    owner: Option<WeakRef<Panel>>,
    owner_ptr: usize,
}

struct TemplatePool {
    template: Weak<dyn IDataTemplate>,
    pool: Ref<RecyclePool>,
}
ferroui_base::ferro_thread_local! {
    // Deviation (winui-repeater/DEVIATIONS.md, WR-06): a weak template-identity registry in
    // place of the attached `PoolInstanceProperty`.
    // FerroUI data templates are interface handles, not dependency objects.
    // The attached pool uses weak template keys; stale entries are released at
    // each template operation and when a wrapper relinquishes its templates.
    static TEMPLATE_POOLS: RefCell<Vec<TemplatePool>> = const { RefCell::new(Vec::new()) };
    static TEMPLATE_POOLS_GENERATION: Cell<u64> = const { Cell::new(0) };
    // While an ItemsRepeater is inside a measure pass, layouts may recycle an entire realized
    // viewport (e.g. 100-250 elements on a fast jump) and immediately request the same number
    // back microseconds later. Deferring cap eviction until the pass ends avoids destroying and
    // rebuilding excess elements mid-pass while preserving the 64-per-key idle memory bound.
    static LAYOUT_RECYCLING_DEPTH: Cell<u32> = const { Cell::new(0) };
    static DEFERRED_TRIM_POOLS: RefCell<Vec<WeakRef<RecyclePool>>> = const { RefCell::new(Vec::new()) };
}

pub(crate) struct LayoutRecyclingGuard;

impl Drop for LayoutRecyclingGuard {
    fn drop(&mut self) {
        let should_trim = LAYOUT_RECYCLING_DEPTH
            .try_with(|depth| {
                let next = depth.get().saturating_sub(1);
                depth.set(next);
                next == 0
            })
            .unwrap_or(false);
        if should_trim {
            let pools = DEFERRED_TRIM_POOLS
                .try_with(|pools| std::mem::take(&mut *pools.borrow_mut()))
                .unwrap_or_default();
            for weak in pools {
                if let Some(pool) = weak.upgrade() {
                    pool.trim_pending.set(false);
                    pool.trim_to_cap(MAX_POOLED_PER_KEY);
                }
            }
        }
    }
}

/// Keyed element pool that preserves the owner when the same panel reuses an
/// element and detaches it when a different panel requests it.
#[repr(C)]
pub struct RecyclePool {
    base: FerroObject,
    elements: RefCell<FxHashMap<String, VecDeque<ElementInfo>>>,
    trim_pending: Cell<bool>,
}

ferro_class! {
    RecyclePool: FerroObject, virtuals RecyclePoolImpl: FerroObjectImpl {
        fn put_element_core(this, element: Ref<Control>, key: &str, owner: Option<Ref<Control>>) -> Result<(), ElementFactoryError>;
        fn try_get_element_core(this, key: &str, owner: Option<Ref<Control>>) -> Result<Option<Ref<Control>>, ElementFactoryError>;
    }
}
ferro_class_info!(RecyclePool {
    new: RecyclePool::new,
    markup: {
        properties: [Count: i32 { get: |pool: &Ref<RecyclePool>| pool.count() as i32 }],
        methods: [
            try fn PutElement(Ref<Control>, String) =>
                |pool: &Ref<RecyclePool>, element: Ref<Control>, key: String| pool.put_element(element, &key),
            try fn PutElement(Ref<Control>, String, Option<Ref<Control>>) =>
                |pool: &Ref<RecyclePool>, element: Ref<Control>, key: String, owner: Option<Ref<Control>>| pool.put_element_with_owner(element, &key, owner),
            try fn TryGetElement(String) -> Option<Ref<Control>> =>
                |pool: &Ref<RecyclePool>, key: String| pool.try_get_element(&key),
            try fn TryGetElement(String, Option<Ref<Control>>) -> Option<Ref<Control>> =>
                |pool: &Ref<RecyclePool>, key: String, owner: Option<Ref<Control>>| pool.try_get_element_with_owner(&key, owner),
            static fn GetReuseKey(Ref<Control>) -> String => |element: Ref<Control>| RecyclePool::get_reuse_key(&element),
            static fn SetReuseKey(Ref<Control>, String) => |element: Ref<Control>, key: String| RecyclePool::set_reuse_key(&element, key),
            static fn GetOriginTemplate(Ref<Control>) -> Option<Rc<dyn IDataTemplate>> =>
                |element: Ref<Control>| RecyclePool::get_origin_template(&element),
            static fn SetOriginTemplate(Ref<Control>, Option<Rc<dyn IDataTemplate>>) =>
                |element: Ref<Control>, template: Option<Rc<dyn IDataTemplate>>| RecyclePool::set_origin_template(&element, template),
            static fn GetPoolInstance(Rc<dyn IDataTemplate>) -> Option<Ref<RecyclePool>> =>
                |template: Rc<dyn IDataTemplate>| RecyclePool::get_pool_instance(&template),
            static fn SetPoolInstance(Rc<dyn IDataTemplate>, Option<Ref<RecyclePool>>) =>
                |template: Rc<dyn IDataTemplate>, pool: Option<Ref<RecyclePool>>| RecyclePool::set_pool_instance(&template, pool),
        ],
    },
});
#[ferroui_base::ferro_override]
impl FerroObjectImpl for RecyclePool {}

ferro_properties! {
    impl RecyclePool {
        pub fn reuse_key_property() -> AttachedProperty<String> {
            FerroProperty::register_attached::<RecyclePool, Control, _>("ReuseKey", String::new())
        }
        fn origin_template_property() -> AttachedProperty<Option<OriginTemplate>> {
            FerroProperty::register_attached::<RecyclePool, Control, _>("OriginTemplate", None)
        }
    }
}

impl RecyclePool {
    pub fn construct() -> Self {
        Self {
            base: FerroObject::construct(),
            elements: RefCell::new(FxHashMap::default()),
            trim_pending: Cell::new(false),
        }
    }
    pub(crate) fn begin_layout_recycling() -> LayoutRecyclingGuard {
        let _ = LAYOUT_RECYCLING_DEPTH.try_with(|depth| depth.set(depth.get().saturating_add(1)));
        LayoutRecyclingGuard
    }
    fn trim_to_cap(&self, cap: usize) {
        let (dead_entries, evicted): (Vec<ElementInfo>, Vec<ElementInfo>) = {
            let mut map = self.elements.borrow_mut();
            let mut dead_entries = Vec::new();
            let mut evicted = Vec::new();
            for bucket in map.values_mut() {
                if bucket.len() <= cap {
                    continue;
                }
                let mut index = 0;
                while index < bucket.len() {
                    let dead = bucket[index]
                        .owner
                        .as_ref()
                        .is_some_and(|weak| weak.upgrade().is_none());
                    if dead {
                        if let Some(entry) = bucket.remove(index) {
                            dead_entries.push(entry);
                        }
                    } else {
                        index += 1;
                    }
                }
                while bucket.len() > cap {
                    if let Some(entry) = bucket.pop_front() {
                        evicted.push(entry);
                    }
                }
            }
            (dead_entries, evicted)
        };
        drop(dead_entries);
        for entry in evicted {
            if let Some(old_owner) = entry.owner.as_ref().and_then(WeakRef::upgrade) {
                old_owner.children().remove(&entry.element);
            }
        }
    }
    pub fn new() -> Ref<Self> {
        instantiate(Self::construct())
    }
    pub fn put_element(&self, element: Ref<Control>, key: &str) -> Result<(), ElementFactoryError> {
        self.put_element_core(element, key, None)
    }
    pub fn put_element_with_owner(
        &self,
        element: Ref<Control>,
        key: &str,
        owner: Option<Ref<Control>>,
    ) -> Result<(), ElementFactoryError> {
        self.put_element_core(element, key, owner)
    }
    pub fn try_get_element(&self, key: &str) -> Result<Option<Ref<Control>>, ElementFactoryError> {
        self.try_get_element_core(key, None)
    }
    pub fn try_get_element_with_owner(
        &self,
        key: &str,
        owner: Option<Ref<Control>>,
    ) -> Result<Option<Ref<Control>>, ElementFactoryError> {
        self.try_get_element_core(key, owner)
    }
    pub fn get_reuse_key(element: &Control) -> String {
        element.get_value(Self::reuse_key_property())
    }
    pub fn set_reuse_key(element: &Control, key: impl Into<String>) {
        element.set_value(Self::reuse_key_property(), key.into());
    }
    pub fn get_origin_template(element: &Control) -> Option<Rc<dyn IDataTemplate>> {
        element
            .get_value(Self::origin_template_property())
            .and_then(|template| {
                template
                    .0
                    .retained
                    .borrow()
                    .clone()
                    .or_else(|| template.0.weak.upgrade())
            })
    }
    pub fn set_origin_template(element: &Control, template: Option<Rc<dyn IDataTemplate>>) {
        if let Some(template) = template {
            if let Some(existing) = element.get_value(Self::origin_template_property()) {
                if std::ptr::addr_eq(existing.0.weak.as_ptr(), Rc::as_ptr(&template)) {
                    *existing.0.retained.borrow_mut() = Some(template);
                    return;
                }
            }
            element.set_value(
                Self::origin_template_property(),
                Some(OriginTemplate(Rc::new(OriginTemplateData {
                    weak: Rc::downgrade(&template),
                    retained: RefCell::new(Some(template)),
                }))),
            );
        } else {
            element.set_value(Self::origin_template_property(), None);
        }
    }
    fn release_origin_template(element: &Control) {
        // A realized element owns its origin, including templates created on
        // demand by selectors. Once pooled, retain only the weak identity to
        // break template -> pool -> element -> template cycles.
        if let Some(origin) = element.get_value(Self::origin_template_property()) {
            let retained = origin.0.retained.borrow_mut().take();
            drop(retained);
        }
    }
    #[inline]
    pub(crate) fn template_pools_generation() -> u64 {
        TEMPLATE_POOLS_GENERATION
            .try_with(Cell::get)
            .unwrap_or(0)
    }
    pub fn get_pool_instance(template: &Rc<dyn IDataTemplate>) -> Option<Ref<Self>> {
        let target = Rc::as_ptr(template);
        TEMPLATE_POOLS.with(|pools| {
            pools
                .borrow()
                .iter()
                .find(|entry| {
                    std::ptr::addr_eq(entry.template.as_ptr(), target)
                        && entry.template.strong_count() > 0
                })
                .map(|entry| entry.pool.clone())
        })
    }
    pub fn set_pool_instance(template: &Rc<dyn IDataTemplate>, pool: Option<Ref<Self>>) {
        Self::prune_template_pools();
        let removed = TEMPLATE_POOLS
            .try_with(|pools| {
                let mut pools = pools.borrow_mut();
                let old = pools
                    .iter()
                    .position(|entry| {
                        std::ptr::addr_eq(entry.template.as_ptr(), Rc::as_ptr(template))
                    })
                    .map(|index| pools.remove(index));
                if let Some(pool) = pool {
                    pools.push(TemplatePool {
                        template: Rc::downgrade(template),
                        pool,
                    });
                }
                old
            })
            .unwrap_or_default();
        drop(removed);
        let _ = TEMPLATE_POOLS_GENERATION.try_with(|g| g.set(g.get().wrapping_add(1)));
    }
    pub(crate) fn prune_template_pools() {
        let (removed, live_pools) = TEMPLATE_POOLS
            .try_with(|pools| {
                let mut pools = pools.borrow_mut();
                let mut removed = Vec::new();
                let mut index = 0;
                while index < pools.len() {
                    if pools[index].template.strong_count() == 0 {
                        removed.push(pools.remove(index));
                    } else {
                        index += 1;
                    }
                }
                if !removed.is_empty() {
                    let _ = TEMPLATE_POOLS_GENERATION.try_with(|g| g.set(g.get().wrapping_add(1)));
                }
                let live_pools: Vec<Ref<RecyclePool>> =
                    pools.iter().map(|entry| entry.pool.clone()).collect();
                (removed, live_pools)
            })
            .unwrap_or_default();
        drop(removed);
        for pool in live_pools {
            pool.prune_dead_owners();
        }
    }
    fn prune_dead_owners(&self) {
        let dropped: Vec<ElementInfo> = {
            let mut map = self.elements.borrow_mut();
            let mut dropped = Vec::new();
            map.retain(|_, bucket| {
                let mut index = 0;
                while index < bucket.len() {
                    let dead = bucket[index]
                        .owner
                        .as_ref()
                        .is_some_and(|weak| weak.upgrade().is_none());
                    if dead {
                        if let Some(info) = bucket.remove(index) {
                            dropped.push(info);
                        }
                    } else {
                        index += 1;
                    }
                }
                !bucket.is_empty()
            });
            dropped
        };
        drop(dropped);
    }
    pub fn count(&self) -> usize {
        self.elements.borrow().values().map(VecDeque::len).sum()
    }
    fn owner_as_panel(
        owner: Option<Ref<Control>>,
    ) -> Result<Option<Ref<Panel>>, ElementFactoryError> {
        owner
            .map(|owner| {
                owner
                    .cast::<Panel>()
                    .ok_or(ElementFactoryError::InvalidOwner)
            })
            .transpose()
    }
}

#[ferroui_base::ferro_override]
impl RecyclePoolImpl for RecyclePool {
    fn put_element_core(
        this: &Self,
        element: Ref<Control>,
        key: &str,
        owner: Option<Ref<Control>>,
    ) -> Result<(), ElementFactoryError> {
        let owner_panel = Self::owner_as_panel(owner)?;
        let owner_ptr = owner_panel
            .as_ref()
            .map_or(0, |panel| (&**panel as *const Panel) as usize);
        let owner = owner_panel.map(|panel| panel.downgrade());
        Self::release_origin_template(&element);
        let defer_eviction = LAYOUT_RECYCLING_DEPTH
            .try_with(|depth| depth.get() > 0)
            .unwrap_or(false);
        let (dead_entries, evicted, needs_deferred_trim) = {
            let mut map = this.elements.borrow_mut();
            let bucket = if let Some(bucket) = map.get_mut(key) {
                bucket
            } else {
                map.entry(key.to_owned()).or_default()
            };
            let mut dead_entries = Vec::new();
            let (evicted, needs_deferred_trim) = if bucket.len() >= MAX_POOLED_PER_KEY {
                if defer_eviction {
                    (None, true)
                } else {
                    // Amortize dead-owner pruning to capacity boundaries instead of scanning O(N) on every put.
                    let mut index = 0;
                    while index < bucket.len() {
                        let dead = bucket[index]
                            .owner
                            .as_ref()
                            .is_some_and(|weak| weak.upgrade().is_none());
                        if dead {
                            if let Some(entry) = bucket.remove(index) {
                                dead_entries.push(entry);
                            }
                        } else {
                            index += 1;
                        }
                    }
                    let evicted = if bucket.len() >= MAX_POOLED_PER_KEY {
                        bucket.pop_front()
                    } else {
                        None
                    };
                    (evicted, false)
                }
            } else {
                (None, false)
            };
            bucket.push_back(ElementInfo {
                element,
                owner,
                owner_ptr,
            });
            (dead_entries, evicted, needs_deferred_trim)
        };
        if needs_deferred_trim && !this.trim_pending.replace(true) {
            let weak = this.to_ref().downgrade();
            let _ = DEFERRED_TRIM_POOLS.try_with(|pools| pools.borrow_mut().push(weak));
        }
        drop(dead_entries);
        if let Some(evicted) = evicted {
            if let Some(old_owner) = evicted.owner.as_ref().and_then(WeakRef::upgrade) {
                old_owner.children().remove(&evicted.element);
            }
        }
        Ok(())
    }
    fn try_get_element_core(
        this: &Self,
        key: &str,
        owner: Option<Ref<Control>>,
    ) -> Result<Option<Ref<Control>>, ElementFactoryError> {
        let owner = Self::owner_as_panel(owner)?;
        let target_ptr = owner
            .as_ref()
            .map_or(0, |panel| (&**panel as *const Panel) as usize);
        let info = {
            let mut map = this.elements.borrow_mut();
            let Some(elements) = map.get_mut(key) else {
                return Ok(None);
            };
            let Some(front) = elements.front() else {
                return Ok(None);
            };
            // O(1) FIFO fast path: the front element is unowned or owned by this same panel
            // (which covers virtually all single-repeater recycling without scanning or shifting).
            if front.owner_ptr == 0 || front.owner_ptr == target_ptr {
                elements.pop_front().expect("checked non-empty")
            } else {
                // Keep upstream's first matching element rule: an unowned element
                // and an element under this owner have equal preference.
                let index = elements
                    .iter()
                    .position(|info| {
                        info.owner_ptr == 0
                            || info.owner_ptr == target_ptr
                            || info.owner.as_ref().is_none_or(|w| w.upgrade().is_none())
                    })
                    .unwrap_or(elements.len() - 1);
                elements.remove(index).expect("valid index")
            }
        };
        if info.owner_ptr != 0 {
            if let Some(old_owner) = info.owner.as_ref().and_then(WeakRef::upgrade) {
                if owner.as_ref() != Some(&old_owner)
                    && !old_owner.children().remove(info.element.clone())
                {
                    return Err(ElementFactoryError::MissingChild);
                }
            }
        }
        Ok(Some(info.element))
    }
}

#[cfg(test)]
mod memory_tests {
    use super::*;

    #[test]
    fn recycle_pool_caps_per_key_and_prunes_dead_owners() {
        let pool = RecyclePool::new();
        let mut first_weak = None;
        for i in 0..80 {
            let ctrl = Control::new();
            if i == 0 {
                first_weak = Some(ctrl.downgrade());
            }
            pool.put_element(ctrl, "k").unwrap();
        }
        assert_eq!(pool.count(), 64);
        assert!(first_weak.unwrap().upgrade().is_none());

        let orphaned_weak = {
            let panel = Panel::new();
            let child = Control::new();
            let weak = child.downgrade();
            panel.children().add(child.clone());
            pool.put_element_with_owner(child, "owned", Some(panel.clone().upcast())).unwrap();
            panel.children().clear();
            weak
        };
        pool.prune_dead_owners();
        assert!(orphaned_weak.upgrade().is_none(), "elements owned by dropped panels must be pruned");
    }
}
