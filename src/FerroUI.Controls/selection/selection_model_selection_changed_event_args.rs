use super::read_only_selection_list_base::{IReadOnlySelectionList, ReadOnlySelectionList};
use super::selected_indexes::SelectedIndexes;
use super::selected_items::{SelectedItems, SelectedItemsUntyped};
use super::index_range::IndexRange;
use crate::ItemsSourceViewOf;
use ferroui_base::{BoxedValue, PropertyValue};
use smallvec::SmallVec;
use std::cell::OnceCell;
use std::rc::Rc;

ferroui_base::ferro_thread_local! {
    static EMPTY_INDEXES: Rc<dyn IReadOnlySelectionList<i32>> = Rc::new(ReadOnlySelectionList::new(Vec::new()));
}

/// The arguments of the selection changed event of a selection model, with
/// untyped items.
pub trait SelectionModelSelectionChangedEventArgs {
    /// Gets the indexes of the items that were removed from the selection.
    fn deselected_indexes(&self) -> Rc<dyn IReadOnlySelectionList<i32>>;

    /// Gets the indexes of the items that were added to the selection.
    fn selected_indexes(&self) -> Rc<dyn IReadOnlySelectionList<i32>>;

    /// Gets the items that were removed from the selection.
    fn deselected_items(&self) -> Rc<dyn IReadOnlySelectionList<Option<BoxedValue>>>;

    /// Gets the items that were added to the selection.
    fn selected_items(&self) -> Rc<dyn IReadOnlySelectionList<Option<BoxedValue>>>;
}

/// The ranges of a change: most are one range, and take no memory of their own.
pub(crate) enum ChangedRanges {
    One(IndexRange),
    Many(Rc<Vec<IndexRange>>),
}

impl ChangedRanges {
    pub(crate) fn as_slice(&self) -> &[IndexRange] {
        match self {
            Self::One(range) => std::slice::from_ref(range),
            Self::Many(ranges) => ranges,
        }
    }

    fn shared(&self) -> Rc<Vec<IndexRange>> {
        match self {
            Self::One(range) => Rc::new(vec![*range]),
            Self::Many(ranges) => ranges.clone(),
        }
    }
}

/// One side of a change as the selection model knows it: its lists are made when somebody asks for them.
pub(crate) struct ChangedSide<T: PropertyValue> {
    pub ranges: Option<ChangedRanges>,
    pub source: Option<ItemsSourceViewOf<T>>,
}

impl<T: PropertyValue> Default for ChangedSide<T> {
    fn default() -> Self {
        Self { ranges: None, source: None }
    }
}

impl<T: PropertyValue> ChangedSide<T> {
    fn visit(&self, visit: &mut dyn FnMut(i32)) {
        for range in self.ranges.iter().flat_map(ChangedRanges::as_slice) {
            (range.begin()..=range.end()).for_each(&mut *visit);
        }
    }

    fn indexes(&self) -> Rc<dyn IReadOnlySelectionList<i32>> {
        match SelectedIndexes::<T>::create(self.ranges.as_ref().map(ChangedRanges::shared)) {
            Some(indexes) => indexes,
            None => EMPTY_INDEXES.with(Rc::clone),
        }
    }

    fn items(&self) -> Rc<dyn IReadOnlySelectionList<Option<T>>> {
        match SelectedItems::create(self.ranges.as_ref().map(ChangedRanges::shared), self.source.clone()) {
            Some(items) => items,
            None => Rc::new(ReadOnlySelectionList::new(Vec::new())),
        }
    }
}

/// The arguments of the selection changed event of a selection model of
/// items of type `T`.
pub struct SelectionModelSelectionChangedEventArgsOf<T: PropertyValue> {
    untyped_deselected_items: OnceCell<Rc<dyn IReadOnlySelectionList<Option<BoxedValue>>>>,
    untyped_selected_items: OnceCell<Rc<dyn IReadOnlySelectionList<Option<BoxedValue>>>>,
    deselected_indexes: OnceCell<Rc<dyn IReadOnlySelectionList<i32>>>,
    selected_indexes: OnceCell<Rc<dyn IReadOnlySelectionList<i32>>>,
    deselected_items: OnceCell<Rc<dyn IReadOnlySelectionList<Option<T>>>>,
    selected_items: OnceCell<Rc<dyn IReadOnlySelectionList<Option<T>>>>,
    /// What the lists that were not given are made of.
    deselected: ChangedSide<T>,
    selected: ChangedSide<T>,
    /// Whether the items that left were given, which are not those of the source any more.
    has_gone: bool,
}

impl<T: PropertyValue> SelectionModelSelectionChangedEventArgsOf<T> {
    pub fn new(
        deselected_indices: Option<Rc<dyn IReadOnlySelectionList<i32>>>,
        selected_indices: Option<Rc<dyn IReadOnlySelectionList<i32>>>,
        deselected_items: Option<Rc<dyn IReadOnlySelectionList<Option<T>>>>,
        selected_items: Option<Rc<dyn IReadOnlySelectionList<Option<T>>>>,
    ) -> Self {
        fn given<L: ?Sized>(list: Option<Rc<L>>) -> OnceCell<Rc<L>> {
            list.map_or_else(OnceCell::new, OnceCell::from)
        }
        Self {
            has_gone: deselected_items.is_some(),
            untyped_deselected_items: OnceCell::new(),
            untyped_selected_items: OnceCell::new(),
            deselected_indexes: given(deselected_indices),
            selected_indexes: given(selected_indices),
            deselected_items: given(deselected_items),
            selected_items: given(selected_items),
            deselected: ChangedSide::default(),
            selected: ChangedSide::default(),
        }
    }

    /// A change of a selection model, `deselected_items` where the items that left are not those of its source any more.
    pub(crate) fn of_change(
        deselected: ChangedSide<T>,
        selected: ChangedSide<T>,
        deselected_items: Option<Rc<dyn IReadOnlySelectionList<Option<T>>>>,
    ) -> Self {
        Self { deselected, selected, ..Self::new(None, None, deselected_items, None) }
    }

    /// Gets the indexes of the items that were removed from the selection.
    pub fn deselected_indexes(&self) -> Rc<dyn IReadOnlySelectionList<i32>> {
        self.deselected_indexes.get_or_init(|| self.deselected.indexes()).clone()
    }

    /// Gets the indexes of the items that were added to the selection.
    pub fn selected_indexes(&self) -> Rc<dyn IReadOnlySelectionList<i32>> {
        self.selected_indexes.get_or_init(|| self.selected.indexes()).clone()
    }

    /// Gets the items that were removed from the selection.
    pub fn deselected_items(&self) -> Rc<dyn IReadOnlySelectionList<Option<T>>> {
        self.deselected_items.get_or_init(|| self.deselected.items()).clone()
    }

    /// Gets the items that were added to the selection.
    pub fn selected_items(&self) -> Rc<dyn IReadOnlySelectionList<Option<T>>> {
        self.selected_items.get_or_init(|| self.selected.items()).clone()
    }

    /// Visits the ranges of indexes that were added to the selection, or those that were removed from it.
    pub(crate) fn visit_ranges(&self, is_selected: bool, visit: &mut dyn FnMut(IndexRange)) {
        let (list, side) = if is_selected { (&self.selected_indexes, &self.selected) } else { (&self.deselected_indexes, &self.deselected) };
        match (&side.ranges, list.get()) {
            (Some(ranges), _) => ranges.as_slice().iter().copied().for_each(visit),
            (None, Some(given)) => given.iter().map(IndexRange::from_index).for_each(visit),
            (None, None) => {}
        }
    }

    /// Whether the items that were removed from the selection left the source.
    pub(crate) fn has_gone(&self) -> bool {
        self.has_gone
    }

    /// The items that were added to the selection, or those that were removed from it, as they are now.
    pub(crate) fn items_now(&self, is_selected: bool) -> SmallVec<[Option<T>; 1]> {
        let (list, side) = if is_selected { (&self.selected_items, &self.selected) } else { (&self.deselected_items, &self.deselected) };
        if let Some(list) = list.get() {
            return list.iter().collect();
        }
        let mut items = SmallVec::new();
        side.visit(&mut |index| items.push(side.source.as_ref().and_then(|source| source.get_at(index as usize))));
        items
    }
}

#[cfg(feature = "language-binding")]
impl SelectionModelSelectionChangedEventArgsOf<BoxedValue> {
    /// Tells a binding the change by its ranges.
    pub(crate) fn tell(&self, has_properties: bool, tell: impl FnOnce(crate::language_binding::SelectionChange<'_>)) {
        fn ranges(side: &ChangedSide<BoxedValue>) -> &[IndexRange] {
            side.ranges.as_ref().map_or(&[], ChangedRanges::as_slice)
        }
        // A listener that asked for the list before made it of the source.
        let gone = self.deselected_items.get().filter(|_| self.has_gone).map(|items| items.to_vec());
        tell(crate::language_binding::SelectionChange::Changed {
            joined: ranges(&self.selected),
            left: ranges(&self.deselected),
            gone: gone.as_deref(),
            is_known: self.deselected.source.is_some(),
            // Where items left the source, the model raises the properties after this.
            has_properties: has_properties && gone.is_none(),
        });
    }
}

impl<T: PropertyValue> SelectionModelSelectionChangedEventArgs for SelectionModelSelectionChangedEventArgsOf<T> {
    fn deselected_indexes(&self) -> Rc<dyn IReadOnlySelectionList<i32>> {
        Self::deselected_indexes(self)
    }

    fn selected_indexes(&self) -> Rc<dyn IReadOnlySelectionList<i32>> {
        Self::selected_indexes(self)
    }

    fn deselected_items(&self) -> Rc<dyn IReadOnlySelectionList<Option<BoxedValue>>> {
        self.untyped_deselected_items
            .get_or_init(|| Rc::new(SelectedItemsUntyped::new(Self::deselected_items(self))))
            .clone()
    }

    fn selected_items(&self) -> Rc<dyn IReadOnlySelectionList<Option<BoxedValue>>> {
        self.untyped_selected_items
            .get_or_init(|| Rc::new(SelectedItemsUntyped::new(Self::selected_items(self))))
            .clone()
    }
}
