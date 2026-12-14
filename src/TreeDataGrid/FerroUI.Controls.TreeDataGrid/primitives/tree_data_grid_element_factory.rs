//! `Primitives/TreeDataGridElementFactory.cs`: creates and recycles the rows, cells and column
//! headers of the presenters.
//!
//! The data an element is created for is the reference's `object`: a cell model ([`CellRef`]), a
//! view column ([`ColumnRef`]), a row of the core ([`RowRef`]) or, for a factory that overrides the
//! creation, any other value; it is passed as `&dyn Any` holding one of these handles. The
//! overridable members of the reference (`CreateElement`, `GetDataRecycleKey`,
//! `GetElementRecycleKey`) are the members of [`TreeDataGridElementFactoryImpl`], which a factory is
//! created with.

use super::{
    TreeDataGridCellsPresenter, TreeDataGridCheckBoxCell, TreeDataGridColumnHeader, TreeDataGridColumnHeadersPresenter,
    TreeDataGridExpanderCell, TreeDataGridRow, TreeDataGridRowsPresenter, TreeDataGridTemplateCell, TreeDataGridTextCell,
};
use crate::models::{CellRef, CheckBoxCell, ColumnRef, TemplateCell};
use ferroui_base::{Ref, StyledElement, TypeInfo, WeakRef};
use ferroui_controls::{Control, Panel};
use ferroui_treedatagrid_core::models::RowRef;
use std::any::Any;
use std::borrow::Cow;
use std::cell::RefCell;
use rustc_hash::FxHashMap;
use std::rc::Rc;

/// A recycle key (the reference's `string`): an element is reused for data whose key is the key of
/// the element. The keys of the factory's own elements are the interned full names of their types
/// ([`type_recycle_key`]), as the reference's are the interned names of .NET types; a factory may
/// return any text.
pub type RecycleKey = Cow<'static, str>;

ferroui_base::ferro_thread_local! {
    static TYPE_RECYCLE_KEYS: RefCell<FxHashMap<usize, &'static str>> = RefCell::new(FxHashMap::default());
}

/// The recycle key of the elements of a type: the full name of the type (`Type.FullName`),
/// computed once per type and thread and kept for the life of the process, as the reference's type
/// names are.
pub fn type_recycle_key(type_info: &'static TypeInfo) -> RecycleKey {
    let key = type_info as *const TypeInfo as usize;
    let name = TYPE_RECYCLE_KEYS.with(|keys| {
        if let Some(name) = keys.borrow().get(&key) {
            return *name;
        }
        let name: &'static str = Box::leak(type_info.full_name().into_boxed_str());
        keys.borrow_mut().insert(key, name);
        name
    });
    Cow::Borrowed(name)
}

/// The overridable members of [`TreeDataGridElementFactory`] (the reference's protected virtual
/// members). Every member defaults to the factory's own behaviour.
pub trait TreeDataGridElementFactoryImpl {
    /// Creates a new element for `data` (`CreateElement`).
    fn create_element(&self, factory: &TreeDataGridElementFactory, data: &dyn Any) -> Ref<Control> {
        factory.default_create_element(data)
    }

    /// The recycle key of the element that shows `data` (`GetDataRecycleKey`).
    fn get_data_recycle_key(&self, factory: &TreeDataGridElementFactory, data: &dyn Any) -> RecycleKey {
        factory.default_data_recycle_key(data)
    }

    /// The recycle key of `element` (`GetElementRecycleKey`).
    fn get_element_recycle_key(&self, factory: &TreeDataGridElementFactory, element: &Control) -> RecycleKey {
        factory.default_element_recycle_key(element)
    }
}

impl<T: TreeDataGridElementFactoryImpl + ?Sized> TreeDataGridElementFactoryImpl for Rc<T> {
    fn create_element(&self, factory: &TreeDataGridElementFactory, data: &dyn Any) -> Ref<Control> {
        (**self).create_element(factory, data)
    }

    fn get_data_recycle_key(&self, factory: &TreeDataGridElementFactory, data: &dyn Any) -> RecycleKey {
        (**self).get_data_recycle_key(factory, data)
    }

    fn get_element_recycle_key(&self, factory: &TreeDataGridElementFactory, element: &Control) -> RecycleKey {
        (**self).get_element_recycle_key(factory, element)
    }
}

/// The behaviour of a factory that overrides nothing.
struct DefaultBehavior;

impl TreeDataGridElementFactoryImpl for DefaultBehavior {}

/// Creates the elements of the presenters and keeps the recycled ones, by recycle key and by the
/// parent they were recycled from.
pub struct TreeDataGridElementFactory {
    recycle_pools: RefCell<RecyclePools>,
    behavior: Box<dyn TreeDataGridElementFactoryImpl>,
}

impl PartialEq for TreeDataGridElementFactory {
    /// Factories compare by identity, so that they can be held in property values.
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl Default for TreeDataGridElementFactory {
    fn default() -> Self {
        Self::construct(Box::new(DefaultBehavior))
    }
}

impl TreeDataGridElementFactory {
    fn construct(behavior: Box<dyn TreeDataGridElementFactoryImpl>) -> Self {
        Self { recycle_pools: RefCell::new(RecyclePools::default()), behavior }
    }

    /// A factory with the default behaviour.
    pub fn new() -> Rc<Self> {
        Rc::new(Self::default())
    }

    /// A factory whose overridable members are those of `behavior` (a subclass of the reference's
    /// factory).
    pub fn with_impl(behavior: impl TreeDataGridElementFactoryImpl + 'static) -> Rc<Self> {
        Rc::new(Self::construct(Box::new(behavior)))
    }

    /// Gets a recycled element for `data`, preferring one recycled from `parent`, or creates one.
    pub fn get_or_create_element(&self, data: &dyn Any, parent: &Control) -> Ref<Control> {
        let recycle_key = self.get_data_recycle_key(data);
        let parent_ref: Ref<StyledElement> = parent.to_ref().upcast();

        // Take the entry while the pools are borrowed; the reparenting below runs code outside the
        // factory.
        let taken = self.recycle_pools.borrow_mut().get_mut(&recycle_key).and_then(|pool| pool.try_take(&parent_ref));

        if let Some((element, old_panel)) = taken {
            if let Some(old_panel) = old_panel {
                old_panel.children().remove(&element);
            }

            debug_assert!(element.parent().is_none_or(|p| p.ptr_eq(&parent_ref)));

            if parent.is_measure_valid() && !Self::is_parent_layouting(parent) {
                parent.invalidate_measure();
            }
            return element;
        }

        // Otherwise create a new element.
        self.create_element(data)
    }

    /// Returns `element` to the pool of its recycle key.
    pub fn recycle_element(&self, element: &Ref<Control>) {
        let recycle_key = self.get_element_recycle_key(element);
        let parent = element.parent();
        let is_panel = parent.as_ref().is_some_and(|parent| parent.is::<Panel>());

        let evicted = self
            .recycle_pools
            .borrow_mut()
            .get_or_insert(recycle_key)
            .add(element.clone(), parent, is_panel);
        if let Some((evicted_element, Some(old_panel))) = evicted {
            old_panel.children().remove(&evicted_element);
        }
    }

    /// Drops all elements currently retained in the factory's recycle pools.
    pub fn clear(&self) {
        let drained = std::mem::take(&mut *self.recycle_pools.borrow_mut());
        drop(drained);
    }

    /// Determines whether an existing element can be reused for the supplied data without returning
    /// it to this factory's recycle pool.
    ///
    /// This is useful for controls which retain a realized child in the visual tree while changing
    /// its model, avoiding a detach and subsequent style reapplication.
    pub fn can_reuse_element(&self, element: &Control, data: &dyn Any) -> bool {
        self.get_element_recycle_key(element) == self.get_data_recycle_key(data)
    }

    /// Creates a new element for `data` through the factory's behaviour (`CreateElement`).
    pub fn create_element(&self, data: &dyn Any) -> Ref<Control> {
        self.behavior.create_element(self, data)
    }

    /// The recycle key of the element that shows `data` (`GetDataRecycleKey`).
    pub fn get_data_recycle_key(&self, data: &dyn Any) -> RecycleKey {
        self.behavior.get_data_recycle_key(self, data)
    }

    /// The recycle key of `element` (`GetElementRecycleKey`).
    pub fn get_element_recycle_key(&self, element: &Control) -> RecycleKey {
        self.behavior.get_element_recycle_key(self, element)
    }

    /// The factory's own `CreateElement`: the control for a check box cell, a template cell, an
    /// expander cell, any other cell, a column header or a row.
    pub fn default_create_element(&self, data: &dyn Any) -> Ref<Control> {
        if let Some(cell) = data.downcast_ref::<CellRef>() {
            if cell.as_any().is::<CheckBoxCell>() {
                return TreeDataGridCheckBoxCell::new().upcast();
            }
            if cell.as_any().is::<TemplateCell>() {
                return TreeDataGridTemplateCell::new().upcast();
            }
            if cell.as_expander_cell().is_some() {
                return TreeDataGridExpanderCell::new().upcast();
            }
            return TreeDataGridTextCell::new().upcast();
        }

        if data.is::<ColumnRef>() {
            return TreeDataGridColumnHeader::new().upcast();
        }

        if data.is::<RowRef>() {
            return TreeDataGridRow::new().upcast();
        }

        panic!("Specified method is not supported.");
    }

    /// The factory's own `GetDataRecycleKey`: the full name of the type of the element
    /// [`default_create_element`](Self::default_create_element) creates for `data`.
    pub fn default_data_recycle_key(&self, data: &dyn Any) -> RecycleKey {
        if let Some(cell) = data.downcast_ref::<CellRef>() {
            if cell.as_any().is::<CheckBoxCell>() {
                return type_recycle_key(TreeDataGridCheckBoxCell::TYPE);
            }
            if cell.as_any().is::<TemplateCell>() {
                return type_recycle_key(TreeDataGridTemplateCell::TYPE);
            }
            if cell.as_expander_cell().is_some() {
                return type_recycle_key(TreeDataGridExpanderCell::TYPE);
            }
            return type_recycle_key(TreeDataGridTextCell::TYPE);
        }

        if data.is::<ColumnRef>() {
            return type_recycle_key(TreeDataGridColumnHeader::TYPE);
        }

        if data.is::<RowRef>() {
            return type_recycle_key(TreeDataGridRow::TYPE);
        }

        panic!("Specified method is not supported.");
    }

    /// The factory's own `GetElementRecycleKey`: the full name of the element's type.
    pub fn default_element_recycle_key(&self, element: &Control) -> RecycleKey {
        type_recycle_key(element.get_type())
    }

    fn is_parent_layouting(parent: &Control) -> bool {
        if let Some(rows) = parent.downcast_ref::<TreeDataGridRowsPresenter>() {
            return rows.is_layout_in_progress();
        }
        if let Some(cells) = parent.downcast_ref::<TreeDataGridCellsPresenter>() {
            return cells.is_layout_in_progress();
        }
        if let Some(headers) = parent.downcast_ref::<TreeDataGridColumnHeadersPresenter>() {
            return headers.is_layout_in_progress();
        }
        false
    }
}

const MAX_POOLED_PER_KEY: usize = 64;

#[inline]
fn parent_key(parent: &Ref<StyledElement>) -> usize {
    (&**parent) as *const StyledElement as usize
}

/// An element in a pool: listed in the bucket of its parent and, when it can be reparented, in the
/// fallback list. Both lists are intrusive, so that taking an element out of either is O(1).
struct Entry {
    element: Ref<Control>,
    parent: Option<WeakRef<StyledElement>>,
    parent_key: Option<usize>,
    parent_previous: Option<usize>,
    parent_next: Option<usize>,
    is_fallback: bool,
    fallback_previous: Option<usize>,
    fallback_next: Option<usize>,
}

/// The elements of a pool recycled from one parent, oldest first.
#[derive(Default)]
struct ParentBucket {
    first: Option<usize>,
    last: Option<usize>,
}

/// The elements of one recycle key.
///
/// Each pooled element is indexed both by its current parent and, when it can be reparented, by the
/// fallback list. An element leaves the pool entirely when it is taken: the pool does not retain
/// controls after they are checked out.
/// The pools of a factory by recycle key. A factory usually reuses the elements of one key many
/// times in a row (the cells of a column, the rows of a presenter), so the pool used last is
/// compared with the key before the key is hashed.
#[derive(Default)]
struct RecyclePools {
    pools: Vec<(RecycleKey, RecyclePool)>,
    index: FxHashMap<RecycleKey, usize>,
    last: Option<usize>,
}

impl RecyclePools {
    fn position(&mut self, key: &str) -> Option<usize> {
        if let Some(last) = self.last {
            if self.pools[last].0.as_ref() == key {
                return Some(last);
            }
        }
        let position = self.index.get(key).copied();
        if position.is_some() {
            self.last = position;
        }
        position
    }

    fn get_mut(&mut self, key: &str) -> Option<&mut RecyclePool> {
        let position = self.position(key)?;
        Some(&mut self.pools[position].1)
    }

    fn get_or_insert(&mut self, key: RecycleKey) -> &mut RecyclePool {
        let position = match self.position(&key) {
            Some(position) => position,
            None => {
                let position = self.pools.len();
                self.index.insert(key.clone(), position);
                self.pools.push((key, RecyclePool::default()));
                self.last = Some(position);
                position
            }
        };
        &mut self.pools[position].1
    }
}

#[derive(Default)]
struct RecyclePool {
    entries: Vec<Option<Entry>>,
    free: Vec<usize>,
    len: usize,
    by_parent: FxHashMap<usize, ParentBucket>,
    fallback_first: Option<usize>,
    fallback_last: Option<usize>,
}

impl RecyclePool {
    fn entry(&mut self, id: usize) -> &mut Entry {
        self.entries[id].as_mut().expect("a pooled entry")
    }

    fn take_entry(&mut self, id: usize) -> Entry {
        self.remove(id);
        let entry = self.entries[id].take().expect("a pooled entry");
        self.free.push(id);
        self.len -= 1;
        entry
    }

    fn add(
        &mut self,
        element: Ref<Control>,
        parent: Option<Ref<StyledElement>>,
        parent_is_panel: bool,
    ) -> Option<(Ref<Control>, Option<Ref<Panel>>)> {
        let evicted = if self.len >= MAX_POOLED_PER_KEY {
            let evict_id = self
                .fallback_first
                .or_else(|| self.entries.iter().position(Option::is_some));
            evict_id.map(|id| {
                let evicted = self.take_entry(id);
                let old_panel = evicted.element.parent().and_then(|p| p.cast::<Panel>());
                (evicted.element, old_panel)
            })
        } else {
            None
        };

        let p_key = parent.as_ref().map(parent_key);
        let p_weak = parent.as_ref().map(Ref::downgrade);
        let entry = Entry {
            element,
            parent: p_weak,
            parent_key: p_key,
            parent_previous: None,
            parent_next: None,
            is_fallback: false,
            fallback_previous: None,
            fallback_next: None,
        };

        let id = match self.free.pop() {
            Some(id) => {
                self.entries[id] = Some(entry);
                id
            }
            None => {
                self.entries.push(Some(entry));
                self.entries.len() - 1
            }
        };
        self.len += 1;

        if let Some(key) = p_key {
            let bucket = self.by_parent.entry(key).or_default();
            let last = bucket.last;
            bucket.last = Some(id);
            if last.is_none() {
                bucket.first = Some(id);
            }
            self.entry(id).parent_previous = last;
            if let Some(last) = last {
                self.entry(last).parent_next = Some(id);
            }
        }

        if parent.is_none() || parent_is_panel {
            self.add_fallback(id);
        }

        evicted
    }

    /// Takes an element, preferring one recycled from `parent`. Returns the element and, when it
    /// was recycled from another panel, that panel, which the caller removes it from.
    fn try_take(&mut self, parent: &Ref<StyledElement>) -> Option<(Ref<Control>, Option<Ref<Panel>>)> {
        let key = parent_key(parent);
        let mut candidate = None;
        while let Some(id) = self.by_parent.get(&key).and_then(|bucket| bucket.first) {
            let matches = self.entries[id]
                .as_ref()
                .and_then(|entry| entry.parent.as_ref())
                .and_then(WeakRef::upgrade)
                .is_some_and(|stored| stored.ptr_eq(parent));
            if matches {
                candidate = Some(id);
                break;
            }
            // Stale bucket entry from a dropped parent (or ABA address reuse): discard it.
            let _ = self.take_entry(id);
        }

        let id = candidate.or(self.fallback_first)?;
        let entry = self.take_entry(id);

        let old_panel = entry
            .element
            .parent()
            .filter(|old_parent| !old_parent.ptr_eq(parent))
            .and_then(|old_parent| old_parent.cast::<Panel>());

        Some((entry.element, old_panel))
    }

    fn remove(&mut self, id: usize) {
        let (key, previous, next) = {
            let entry = self.entry(id);
            (entry.parent_key, entry.parent_previous.take(), entry.parent_next.take())
        };

        if let Some(key) = key {
            if let Some(previous) = previous {
                self.entry(previous).parent_next = next;
            }
            if let Some(next) = next {
                self.entry(next).parent_previous = previous;
            }
            let empty = match self.by_parent.get_mut(&key) {
                Some(bucket) => {
                    if previous.is_none() {
                        bucket.first = next;
                    }
                    if next.is_none() {
                        bucket.last = previous;
                    }
                    bucket.first.is_none()
                }
                None => false,
            };
            if empty {
                self.by_parent.remove(&key);
            }
        }

        if self.entry(id).is_fallback {
            self.remove_fallback(id);
        }
    }

    fn add_fallback(&mut self, id: usize) {
        let last = self.fallback_last;
        {
            let entry = self.entry(id);
            entry.is_fallback = true;
            entry.fallback_previous = last;
        }

        match last {
            Some(last) => self.entry(last).fallback_next = Some(id),
            None => self.fallback_first = Some(id),
        }

        self.fallback_last = Some(id);
    }

    fn remove_fallback(&mut self, id: usize) {
        let (previous, next) = {
            let entry = self.entry(id);
            entry.is_fallback = false;
            (entry.fallback_previous.take(), entry.fallback_next.take())
        };

        match previous {
            Some(previous) => self.entry(previous).fallback_next = next,
            None => self.fallback_first = next,
        }

        match next {
            Some(next) => self.entry(next).fallback_previous = previous,
            None => self.fallback_last = previous,
        }
    }
}

#[cfg(test)]
mod memory_tests {
    use super::*;
    use ferroui_controls::StackPanel;

    #[test]
    fn recycle_pool_does_not_retain_parent_and_bounds_pool_size() {
        let factory = TreeDataGridElementFactory::new();
        let panel_weak = {
            let panel = StackPanel::new();
            let weak = panel.downgrade();
            let child = Control::new();
            panel.children().add(child.clone());
            factory.recycle_element(&child);
            panel.children().remove(&child);
            weak
        };
        assert!(panel_weak.upgrade().is_none(), "factory recycle pool must not hold a strong parent ref");

        let mut first_weak = None;
        for i in 0..80 {
            let ctrl = Control::new();
            if i == 0 {
                first_weak = Some(ctrl.downgrade());
            }
            factory.recycle_element(&ctrl);
        }
        assert!(
            first_weak.unwrap().upgrade().is_none(),
            "oldest pooled element must be evicted once per-key cap is exceeded"
        );

        let last = Control::new();
        let last_weak = last.downgrade();
        factory.recycle_element(&last);
        drop(last);
        assert!(last_weak.upgrade().is_some());
        factory.clear();
        assert!(last_weak.upgrade().is_none(), "clear() must drop all pooled elements");
    }
}
