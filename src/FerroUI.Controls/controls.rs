use crate::Control;
use ferroui_base::collections::{FerroList, ResetBehavior};
use ferroui_base::{IntoRef, Ref};
use std::ops::Deref;

/// A collection of [`Control`]s.
///
/// The value is a shared handle: clones refer to the same collection, and
/// handles compare by identity.
#[derive(Clone, PartialEq, Debug)]
pub struct Controls {
    list: FerroList<Ref<Control>>,
}

impl Default for Controls {
    fn default() -> Self {
        Self::new()
    }
}

impl Controls {
    /// Creates an empty collection.
    pub fn new() -> Self {
        let list = FerroList::new();
        list.set_reset_behavior(ResetBehavior::Remove);
        Self { list }
    }

    /// Creates a collection with the initial items.
    pub fn from_items(items: impl IntoIterator<Item = Ref<Control>>) -> Self {
        let result = Self::new();
        result.list.add_range(items);
        result
    }

    /// Adds a control (of any class) to the collection.
    pub fn add(&self, item: impl IntoRef<Control>) {
        self.list.add(item.into_ref());
    }

    /// Inserts a control (of any class) at the specified index.
    pub fn insert(&self, index: usize, item: impl IntoRef<Control>) {
        self.list.insert(index, item.into_ref());
    }

    /// Removes a control (of any class) from the collection. Returns true if
    /// it was present.
    pub fn remove(&self, item: impl IntoRef<Control>) -> bool {
        match self.index_of(&item.into_ref()) {
            Some(index) => {
                self.list.remove_at(index);
                true
            }
            None => false,
        }
    }

    /// The index of a control in the collection, which has every control once.
    pub fn index_of(&self, item: &Ref<Control>) -> Option<usize> {
        self.list.index_of_distinct(item)
    }

    /// Replaces the control at `index`.
    pub fn set(&self, index: usize, item: impl IntoRef<Control>) {
        self.list.set(index, item.into_ref());
    }
}

impl Deref for Controls {
    type Target = FerroList<Ref<Control>>;

    fn deref(&self) -> &Self::Target {
        &self.list
    }
}
