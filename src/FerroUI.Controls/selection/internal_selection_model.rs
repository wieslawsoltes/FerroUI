use ferroui_base::utilities::SharedSort;
use super::i_selection_model::ISelectionModel;
use super::index_range::IndexRange;
use super::read_only_selection_list_base::IReadOnlySelectionList;
use super::selected_places::SelectedPlaces;
use super::selection_model::{finally, SelectionModel, SelectionModelImpl};
use super::selection_model_indexes_changed_event_args::SelectionModelIndexesChangedEventArgs;
use super::selection_model_selection_changed_event_args::{
    SelectionModelSelectionChangedEventArgs, SelectionModelSelectionChangedEventArgsOf,
};
use crate::items_source::{items_equal, ItemsChangedEventArgs, ItemsSource, ItemsView};
use ferroui_base::collections::{
    CollectionChangedHandler, FerroList, NotifyCollectionChangedAction, NotifyCollectionChangedEventArgs,
};
use ferroui_base::data::model::{Event, INotifyPropertyChanged};
use ferroui_base::reactive::IDisposable;
use ferroui_base::BoxedValue;
use smallvec::SmallVec;
use std::any::TypeId;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::{Deref, Range};
use std::rc::{Rc, Weak};

#[cfg(test)]
ferroui_base::ferro_thread_local! {
    /// How often an item was asked for its key.
    pub(super) static KEYS_ASKED: Cell<usize> = const { Cell::new(0) };
}

/// The type, the number and the text of an item, or nothing of an item that is null.
type ItemKey<'a> = (Option<TypeId>, u64, &'a str);

/// What an item is looked up by among others: two that have a key are equal when their keys are. `None` for the types of an application,
/// whose values can only be compared one with another.
fn key_of(item: &Option<BoxedValue>) -> Option<ItemKey<'_>> {
    #[cfg(test)]
    KEYS_ASKED.set(KEYS_ASKED.get() + 1);
    let Some(item) = item else { return Some((None, 0, "")) };
    let id = item.value_type_id();
    macro_rules! numbers {
        ($($type:ty),*) => {
            $(if id == TypeId::of::<$type>() {
                return item.downcast_ref::<$type>().map(|number| (Some(id), *number as u64, ""));
            })*
        };
    }
    if id == TypeId::of::<String>() {
        return item.downcast_ref::<String>().map(|text| (Some(id), 0, text.as_str()));
    }
    numbers!(i32, i64, u32, u64, isize, usize, i16, u16, i8, u8);
    // As the values compare: both zeros are equal, and what is no number equals another that is none.
    let bits = |number: f64| if number.is_nan() { f64::NAN.to_bits() } else { (number + 0.0).to_bits() };
    if id == TypeId::of::<f64>() {
        return item.downcast_ref::<f64>().map(|number| (Some(id), bits(*number), ""));
    }
    if id == TypeId::of::<f32>() {
        return item.downcast_ref::<f32>().map(|number| (Some(id), bits(f64::from(*number)), ""));
    }
    None
}

/// Items that others are looked up in. Up to two of them are compared with each other item, which costs less than its key, and so are
/// those that have no key.
#[derive(Default)]
struct ItemSet<'a> {
    compared: SmallVec<[&'a Option<BoxedValue>; 2]>,
    by_key: HashMap<ItemKey<'a>, usize>,
}

impl<'a> ItemSet<'a> {
    fn insert(&mut self, item: &'a Option<BoxedValue>, key: Option<ItemKey<'a>>) {
        match key {
            Some(key) if self.compared.len() >= self.compared.inline_size() => *self.by_key.entry(key).or_insert(0) += 1,
            _ => self.compared.push(item),
        }
    }

    fn is_empty(&self) -> bool {
        self.compared.is_empty() && self.by_key.is_empty()
    }

    fn contains(&self, item: &'a Option<BoxedValue>) -> bool {
        self.compared.contains(&item) || (!self.by_key.is_empty() && key_of(item).is_some_and(|key| self.by_key.contains_key(&key)))
    }

    /// Takes one item that equals `item` out of the set. Of the compared ones the last is looked at first.
    fn take(&mut self, item: &'a Option<BoxedValue>) -> bool {
        if let Some(place) = self.compared.iter().rposition(|compared| *compared == item) {
            self.compared.swap_remove(place);
            return true;
        }
        if self.by_key.is_empty() {
            return false;
        }
        let Some(key) = key_of(item) else { return false };
        let Some(count) = self.by_key.get_mut(&key) else { return false };
        *count -= 1;
        if *count == 0 {
            self.by_key.remove(&key);
        }
        true
    }
}

/// The list of selected items that can be written to: a notifying list of
/// untyped, nullable items.
pub type WritableSelectedItems = Rc<FerroList<Option<BoxedValue>>>;

/// The selection model of the selecting items controls: an untyped
/// selection model that keeps a writable list of the selected items in sync
/// with the selection, both ways.
///
/// It derives from the untyped [`SelectionModel`]: it owns the model,
/// overrides its virtual members through [`SelectionModelImpl`] and
/// dereferences to it, so every member of the model is available on it. It
/// implements [`ISelectionModel`] itself, so an `Rc<InternalSelectionModel>`
/// is used wherever an `Rc<dyn ISelectionModel>` is expected.
pub struct InternalSelectionModel {
    model: Rc<SelectionModel<BoxedValue>>,
    writable_selected_items: RefCell<Option<WritableSelectedItems>>,
    /// The selected items in the order they were selected, while nobody has asked for the list of them: it is made of them then.
    kept_items: RefCell<SmallVec<[Option<BoxedValue>; 1]>>,
    /// Whether there is a list, of no items too. One item that can be selected at a time has none until something is done to the list.
    has_list: Cell<bool>,
    /// Where each item of the list is in the source: what leaves the selection is found in the list by it, not by a search for every
    /// item, and the items are known in the order of the source. `None` where others changed the list, or where two of its items are equal
    /// and the one that left the selection was not the first.
    places: RefCell<Option<SelectedPlaces>>,
    /// Where the items are in the list that left the source, until the change of the selection is told.
    gone_places: RefCell<SmallVec<[Range<usize>; 1]>>,
    selected_items_handler: Rc<CollectionChangedHandler<Option<BoxedValue>>>,
    selected_items_subscription: Cell<Option<u64>>,
    ignore_model_changes: Cell<i32>,
    ignore_selected_items_changes: Cell<bool>,
    skip_sync_from_selected_items: Cell<bool>,
    is_resetting: Cell<bool>,
    /// A binding has the list of the selected items, and none is kept here.
    #[cfg(feature = "language-binding")]
    leaves_items: Cell<bool>,
    /// The binding hears every property.
    #[cfg(feature = "language-binding")]
    is_watched: Cell<bool>,
}

impl Deref for InternalSelectionModel {
    type Target = SelectionModel<BoxedValue>;

    fn deref(&self) -> &SelectionModel<BoxedValue> {
        &self.model
    }
}

impl InternalSelectionModel {
    pub fn new() -> Rc<Self> {
        let result = Rc::new_cyclic(|this: &Weak<Self>| {
            let weak = this.clone();
            Self {
                model: SelectionModel::new(),
                writable_selected_items: RefCell::new(None),
                kept_items: RefCell::new(SmallVec::new()),
                has_list: Cell::new(false),
                places: RefCell::new(Some(SelectedPlaces::default())),
                gone_places: RefCell::new(SmallVec::new()),
                selected_items_handler: Rc::new(move |e: &NotifyCollectionChangedEventArgs<'_, Option<BoxedValue>>| {
                    if let Some(this) = weak.upgrade() {
                        this.on_selected_items_collection_changed(&e.into());
                    }
                }),
                selected_items_subscription: Cell::new(None),
                ignore_model_changes: Cell::new(0),
                ignore_selected_items_changes: Cell::new(false),
                skip_sync_from_selected_items: Cell::new(false),
                is_resetting: Cell::new(false),
                #[cfg(feature = "language-binding")]
                leaves_items: Cell::new(false),
                #[cfg(feature = "language-binding")]
                is_watched: Cell::new(false),
            }
        });

        let weak: Weak<Self> = Rc::downgrade(&result);
        let derived: Weak<dyn SelectionModelImpl<BoxedValue>> = weak;
        result.model.set_derived(derived);

        let this = Rc::downgrade(&result);
        result.model.selection_changed(move |e| {
            if let Some(this) = this.upgrade() {
                this.on_selection_changed(e);
            }
        }).detach();

        let this = Rc::downgrade(&result);
        result.model.source_reset(move || {
            if let Some(this) = this.upgrade() {
                this.sync_from_selected_items();
            }
        }).detach();

        result
    }

    /// The untyped selection model this model derives from.
    pub fn model(&self) -> &Rc<SelectionModel<BoxedValue>> {
        &self.model
    }

    /// Leaves the list of the selected items to a binding, which has the items.
    #[cfg(feature = "language-binding")]
    pub(crate) fn leave_items(&self) {
        if !self.leaves_items.replace(true) {
            self.unsubscribe_from_selected_items();
            drop(self.writable_selected_items.take());
            drop(self.kept_items.take());
            self.has_list.set(false);
            self.forget_places();
        }
    }

    #[cfg(feature = "language-binding")]
    fn leaves_items(&self) -> bool {
        self.leaves_items.get()
    }

    #[cfg(not(feature = "language-binding"))]
    #[inline(always)]
    fn leaves_items(&self) -> bool {
        false
    }

    /// Whether the list of the selected items a binding has follows a change of the selection: not one that list made, nor one of another source or
    /// of items that are all others, after which the list says what is selected.
    #[cfg(feature = "language-binding")]
    pub(crate) fn is_followed(&self) -> bool {
        self.ignore_model_changes.get() == 0
    }

    /// Selects by the list of the selected items a binding has, which does not follow what `select` changes.
    #[cfg(feature = "language-binding")]
    pub(crate) fn select_listed(&self, select: impl FnOnce(&SelectionModel<BoxedValue>)) {
        self.ignore_model_changes.set(self.ignore_model_changes.get() + 1);
        let _finally = finally(|| self.ignore_model_changes.set(self.ignore_model_changes.get() - 1));
        self.model.begin_batch_update();
        select(&self.model);
        self.model.end_batch_update();
    }

    #[cfg(feature = "language-binding")]
    pub(crate) fn watch(&self, is_watched: bool) {
        self.is_watched.set(is_watched);
    }

    #[cfg(feature = "language-binding")]
    pub(crate) fn is_watched(&self) -> bool {
        self.is_watched.get()
    }

    /// Gets the writable list of the selected items.
    pub fn writable_selected_items(&self) -> WritableSelectedItems {
        if self.leaves_items() {
            return Rc::new(FerroList::from_items(ISelectionModel::selected_items(&*self.model).to_vec()));
        }
        let items = self.writable_selected_items.borrow().clone();

        match items {
            Some(items) => items,
            None => {
                let items: WritableSelectedItems = Rc::new(FerroList::from_items(self.kept_items.take()));
                self.has_list.set(true);
                *self.writable_selected_items.borrow_mut() = Some(items.clone());
                self.subscribe_to_selected_items();
                items
            }
        }
    }

    /// Whether there is a list, or an item for it.
    fn has_selected_items(&self) -> bool {
        if !self.kept_items.borrow().is_empty() {
            self.has_list.set(true);
        }
        self.has_list.get()
    }

    /// Others changed the list, or the source as nobody could follow.
    fn forget_places(&self) {
        *self.places.borrow_mut() = None;
        self.gone_places.borrow_mut().clear();
    }

    /// Whether the selected items are kept as those of the source: the control needs none of its own for a reset, which takes them from
    /// the source before it is told.
    pub(crate) fn knows_places(&self) -> bool {
        self.places.borrow().is_some()
    }

    /// The selected items as they were at the last change, in the order of the source where that is known.
    pub(crate) fn items_before_reset(&self) -> Vec<Option<BoxedValue>> {
        let listed = self.writable_selected_items.borrow().as_ref().map(|items| items.snapshot());
        let kept = self.kept_items.borrow();
        let items = listed.as_ref().map_or(kept.as_slice(), |items| items.as_slice());
        match self.places.borrow().as_ref() {
            Some(places) => places.in_source_order().filter_map(|place| items.get(place).cloned()).collect(),
            None => items.to_vec(),
        }
    }

    /// The selected items in the order they were selected, whoever has them.
    #[cfg(test)]
    pub(crate) fn items_in_selection_order(&self) -> Vec<Option<BoxedValue>> {
        let listed = self.writable_selected_items.borrow().as_ref().map(|items| items.to_vec());
        listed.unwrap_or_else(|| self.kept_items.borrow().to_vec())
    }

    /// Sets the writable list of the selected items; `None` assigns a new,
    /// empty list.
    pub fn set_writable_selected_items(&self, value: Option<WritableSelectedItems>) {
        let value = value.unwrap_or_else(|| Rc::new(FerroList::new()));
        let current = self.writable_selected_items.borrow().clone();

        if !current.is_some_and(|current| Rc::ptr_eq(&current, &value)) {
            self.unsubscribe_from_selected_items();
            drop(self.kept_items.take());
            self.has_list.set(true);
            self.forget_places();
            *self.writable_selected_items.borrow_mut() = Some(value.clone());
            self.sync_from_selected_items();
            self.subscribe_to_selected_items();

            if self.model.node().items_view().is_none() {
                self.model.set_init_selected_items(ItemsSource::from(value));
            }

            self.model.raise_property_changed("WritableSelectedItems");
        }
    }

    /// Assigns the source and, if given, the writable list of the selected
    /// items in one step.
    pub fn update(&self, source: Option<ItemsSource>, selected_items: Option<Option<WritableSelectedItems>>) {
        let previous_source = self.model.source();
        let previous_writable_selected_items =
            self.has_selected_items().then(|| self.writable_selected_items.borrow().clone());
        let is_given = selected_items.is_some();

        self.model.base_on_source_collection_change_started();

        {
            let _finally = finally(|| self.skip_sync_from_selected_items.set(false));
            self.skip_sync_from_selected_items.set(true);
            self.model.set_source(source);

            if let Some(selected_items) = selected_items {
                self.set_writable_selected_items(selected_items);
            }
        }

        let writable_selected_items_changed = match previous_writable_selected_items {
            None => self.has_list.get(),
            Some(previous) => match (previous, &*self.writable_selected_items.borrow()) {
                (Some(previous), Some(current)) => !Rc::ptr_eq(&previous, current),
                // The items were kept here: another list was given, or somebody asked for the list of them.
                (None, Some(_)) => is_given,
                (_, None) => false,
            },
        };

        // We skipped the sync from WritableSelectedItems before; do it now that both
        // the source and WritableSelectedItems are updated.
        if writable_selected_items_changed {
            self.model.base_on_source_collection_change_finished();
            self.sync_from_selected_items();
        } else if previous_source != self.model.source() {
            self.sync_from_selected_items();
            self.model.base_on_source_collection_change_finished();
        } else {
            self.model.base_on_source_collection_change_finished();
        }
    }

    fn sync_to_selected_items(&self) {
        if !self.has_selected_items() {
            return;
        }

        let selected_items = self.model.selected_items();
        self.forget_places();
        if selected_items.count() == 0 {
            *self.places.borrow_mut() = Some(SelectedPlaces::default());
        }

        let writable_selected_items = self.writable_selected_items.borrow().clone();
        let Some(writable_selected_items) = writable_selected_items else {
            let before = self.kept_items.replace(selected_items.iter().collect());
            drop(before);
            return;
        };

        if !Self::sequence_equal(&writable_selected_items, &*selected_items) {
            let _finally = finally(|| self.ignore_selected_items_changes.set(false));
            self.ignore_selected_items_changes.set(true);
            writable_selected_items.clear();

            for i in selected_items.iter() {
                writable_selected_items.add(i);
            }
        }
    }

    fn sync_from_selected_items(&self) {
        let has_selected_items = self.has_selected_items();
        let Some(source) = self.model.source().filter(|_| has_selected_items) else {
            return;
        };

        if self.skip_sync_from_selected_items.get() {
            return;
        }

        let _finally = finally(|| self.ignore_model_changes.set(self.ignore_model_changes.get() - 1));
        self.ignore_model_changes.set(self.ignore_model_changes.get() + 1);

        self.model.begin_batch_update();
        self.model.clear();

        let mut places = SelectedPlaces::default();
        // An item that is there twice, or one of several where one can be selected, is not one selected place.
        let mut is_each_once = true;
        let is_multiple = !self.model.single_select();
        let mut select = |item: &Option<BoxedValue>| {
            let index = source.index_of(item);

            if index == -1 {
                return false;
            }
            self.model.select(index);
            is_each_once &= !places.contains(index) && (is_multiple || places.is_empty());
            places.push(IndexRange::from_index(index));
            true
        };

        let writable_selected_items = self.writable_selected_items.borrow().clone();
        match writable_selected_items {
            Some(writable_selected_items) => {
                let mut i = 0;

                while i < writable_selected_items.count() {
                    if select(&writable_selected_items.get(i)) {
                        i += 1;
                    } else {
                        writable_selected_items.remove_at(i);
                    }
                }
            }
            None => {
                let mut kept = self.kept_items.take();
                kept.retain(|item| select(item));
                self.kept_items.replace(kept);
            }
        }

        self.gone_places.borrow_mut().clear();
        *self.places.borrow_mut() = is_each_once.then_some(places);
        self.model.end_batch_update();
    }

    fn subscribe_to_selected_items(&self) {
        let writable_selected_items = self.writable_selected_items.borrow().clone();

        if let Some(writable_selected_items) = writable_selected_items {
            let token = writable_selected_items.add_collection_changed(self.selected_items_handler.clone());
            self.selected_items_subscription.set(Some(token));
        }
    }

    fn unsubscribe_from_selected_items(&self) {
        let writable_selected_items = self.writable_selected_items.borrow().clone();

        if let (Some(writable_selected_items), Some(token)) =
            (writable_selected_items, self.selected_items_subscription.take())
        {
            writable_selected_items.remove_collection_changed(token);
        }
    }

    fn on_selection_changed(&self, e: &SelectionModelSelectionChangedEventArgsOf<BoxedValue>) {
        if self.leaves_items() {
            return;
        }
        let mut leaving = self.gone_places.take();
        if self.ignore_model_changes.get() > 0 {
            // The list says what is selected, and what left the source is still in it.
            if !leaving.is_empty() {
                self.forget_places();
            }
            return;
        }

        let selected = e.items_now(true);

        // Nobody has the list yet, and one item is all it can have.
        if self.model.single_select() && !self.has_list.get() {
            let mut places = SelectedPlaces::default();
            e.visit_ranges(true, &mut |range| places = SelectedPlaces::of(range.end()));
            *self.places.borrow_mut() = Some(places);
            let before = self.kept_items.replace(selected.into_iter().next_back().into_iter().collect());
            drop(before);
            return;
        }

        self.has_list.set(true);
        let mut places = self.places.take();
        if let Some(places) = places.as_mut().filter(|_| !e.has_gone()) {
            let mut ranges = SmallVec::<[IndexRange; 2]>::new();
            e.visit_ranges(false, &mut |range| ranges.push(range));
            ranges.sort_shared_by_key(IndexRange::begin);
            places.remove(&ranges, |left| leaving.push(left));
        }

        let writable_selected_items = self.writable_selected_items.borrow().clone();
        let Some(items) = writable_selected_items else {
            let mut items = self.kept_items.take();
            places = places.filter(|_| Self::are_first(&items, &leaving));
            if places.is_none() {
                leaving = Self::first_places(&items, &e.items_now(false));
            }
            for left in leaving {
                items.drain(left);
            }
            if items.is_empty() {
                places = Some(SelectedPlaces::default());
            }
            items.extend(selected);
            self.kept_items.replace(items);
            self.keep_places(places, e);
            return;
        };

        let _finally = finally(|| self.ignore_selected_items_changes.set(false));
        self.ignore_selected_items_changes.set(true);

        // Who else hears of the list hears of its items one by one.
        let own_handlers = usize::from(self.selected_items_subscription.get().is_some());
        let is_heard = items.collection_changed_handler_count() > own_handlers || items.property_changed().has_handlers();
        if is_heard {
            for i in e.items_now(false) {
                items.remove(&i);
            }
            for i in selected {
                items.add(i);
            }
            return;
        }
        places = places.filter(|_| Self::are_first(&items.snapshot(), &leaving));
        if places.is_none() {
            leaving = Self::first_places(&items.snapshot(), &e.items_now(false));
        }
        for left in leaving {
            items.remove_range(left.start, left.len());
        }
        if items.is_empty() {
            places = Some(SelectedPlaces::default());
        }
        items.add_range(selected);
        self.keep_places(places, e);
    }

    /// Whether the items at `leaving`, each place without the items before it, are those that leave the list: of items that are equal
    /// the first one does, so none of what stays before them is equal to one of them. Of items without a key ([`key_of`]) the one that
    /// was deselected leaves: to find an equal one, each that leaves would be compared with each that stays.
    fn are_first(items: &[Option<BoxedValue>], leaving: &[Range<usize>]) -> bool {
        // What stays, and what leaves after it.
        let mut parts = SmallVec::<[(&[Option<BoxedValue>], &[Option<BoxedValue>]); 2]>::new();
        let (mut rest, mut count) = (items, 0);
        for left in leaving {
            // The source changed twice before it was told, the second time further to the front.
            let Some(between) = left.start.checked_sub(count) else { return false };
            let (stays, after) = rest.split_at(between);
            let (leaves, after) = after.split_at(left.len());
            parts.push((stays, leaves));
            (rest, count) = (after, left.start);
        }
        // From the last part to the first, so that what stays is looked up once among all that leaves after it.
        let mut left = ItemSet::default();
        parts.into_iter().rev().all(|(stays, leaves)| {
            for item in leaves {
                if let Some(key) = key_of(item) {
                    left.insert(item, Some(key));
                }
            }
            left.is_empty() || !stays.iter().any(|item| left.contains(item))
        })
    }

    /// Where the items `gone` are in the list, each place without the items before it: of items that are equal the first one leaves.
    fn first_places(items: &[Option<BoxedValue>], gone: &[Option<BoxedValue>]) -> SmallVec<[Range<usize>; 1]> {
        let mut left = ItemSet::default();
        // The first one is found first, as both are mostly in one order.
        gone.iter().rev().for_each(|item| left.insert(item, key_of(item)));
        let mut places = SmallVec::<[Range<usize>; 1]>::new();
        let mut stays = 0;
        for item in items {
            if left.is_empty() {
                break;
            }
            if !left.take(item) {
                stays += 1;
                continue;
            }
            match places.last_mut() {
                Some(last) if last.start == stays => last.end += 1,
                _ => places.push(stays..stays + 1),
            }
        }
        places
    }

    /// The items a change selected are the last of the list.
    fn keep_places(&self, mut places: Option<SelectedPlaces>, e: &SelectionModelSelectionChangedEventArgsOf<BoxedValue>) {
        if let Some(places) = &mut places {
            e.visit_ranges(true, &mut |range| places.push(range));
        }
        *self.places.borrow_mut() = places;
    }

    /// The items of the list move with those of the source.
    fn follow_source(&self, e: &ItemsChangedEventArgs<'_>) {
        let mut followed = self.places.borrow_mut();
        let Some(places) = followed.as_mut() else { return };
        let is_told_where = match e.action {
            NotifyCollectionChangedAction::Replace | NotifyCollectionChangedAction::Move => e.old_starting_index >= 0,
            _ => true,
        };
        if !is_told_where || !self.model.base_is_valid_collection_change(e) {
            *followed = None;
            return;
        }

        let (added, left) = (e.new_items.len() as i32, e.old_items.len() as i32);
        if e.action != NotifyCollectionChangedAction::Add {
            let mut gone = self.gone_places.borrow_mut();
            places.source_removed(e.old_starting_index, left, |left| gone.push(left));
        }
        match e.action {
            NotifyCollectionChangedAction::Add | NotifyCollectionChangedAction::Replace => {
                places.source_added(e.new_starting_index, added);
            }
            NotifyCollectionChangedAction::Move => {
                let is_after = e.new_starting_index > e.old_starting_index;
                places.source_added(e.new_starting_index - if is_after { left - 1 } else { 0 }, added);
            }
            _ => {}
        }
    }

    fn on_selected_items_collection_changed(&self, e: &ItemsChangedEventArgs<'_>) {
        if self.ignore_selected_items_changes.get() {
            return;
        }
        self.forget_places();

        let Some(writable_selected_items) = self.writable_selected_items.borrow().clone() else {
            panic!("CollectionChanged raised but we don't have items.");
        };

        let remove = || {
            for i in e.old_items {
                let index = Self::index_of(&self.model.source(), &i);

                if index != -1 {
                    self.model.deselect(index);
                }
            }
        };

        let _finally = finally(|| self.ignore_model_changes.set(self.ignore_model_changes.get() - 1));
        self.model.begin_batch_update();
        self.ignore_model_changes.set(self.ignore_model_changes.get() + 1);

        match e.action {
            NotifyCollectionChangedAction::Add => self.add(e.new_items),
            NotifyCollectionChangedAction::Remove => remove(),
            NotifyCollectionChangedAction::Replace => {
                remove();
                self.add(e.new_items);
            }
            NotifyCollectionChangedAction::Reset => {
                self.model.clear();
                self.add(ItemsView::from_slice(&writable_selected_items.snapshot()));
            }
            NotifyCollectionChangedAction::Move => {}
        }

        // The update is committed while changes of the model are still ignored.
        self.model.end_batch_update();
    }

    fn add(&self, new_items: ItemsView<'_>) {
        for i in new_items {
            let index = Self::index_of(&self.model.source(), &i);

            if index != -1 {
                self.model.select(index);
            }
        }
    }

    fn index_of(source: &Option<ItemsSource>, item: &Option<BoxedValue>) -> i32 {
        match source {
            Some(source) => source.index_of(item),
            None => -1,
        }
    }

    fn sequence_equal(
        first: &FerroList<Option<BoxedValue>>,
        second: &dyn IReadOnlySelectionList<Option<BoxedValue>>,
    ) -> bool {
        let first = first.snapshot();
        let mut e2 = second.iter();

        for item in first.iter() {
            match e2.next() {
                Some(other) if items_equal(item, &other) => {}
                _ => return false,
            }
        }

        e2.next().is_none()
    }
}

impl SelectionModelImpl<BoxedValue> for InternalSelectionModel {
    fn set_source(&self, model: &SelectionModel<BoxedValue>, value: Option<ItemsSource>) {
        if model.source() == value {
            return;
        }

        let has_old_selection = model.source().is_some() && value.is_some() && !self.leaves_items();

        if has_old_selection {
            self.has_list.set(true);
        }

        {
            let _finally = finally(|| {
                self.ignore_model_changes.set(self.ignore_model_changes.get() - 1);
                self.ignore_selected_items_changes.set(false);
            });
            self.ignore_selected_items_changes.set(true);
            self.ignore_model_changes.set(self.ignore_model_changes.get() + 1);
            model.base_set_source(value);
        }

        if has_old_selection {
            self.sync_from_selected_items();
        } else {
            self.sync_to_selected_items();
        }
    }

    fn on_source_collection_changed(&self, model: &SelectionModel<BoxedValue>, e: &ItemsChangedEventArgs<'_>) {
        if e.action == NotifyCollectionChangedAction::Reset {
            self.ignore_model_changes.set(self.ignore_model_changes.get() + 1);
            self.is_resetting.set(true);
        } else {
            self.follow_source(e);
        }

        model.base_on_source_collection_changed(e);
    }

    fn on_source_collection_change_finished(&self, model: &SelectionModel<BoxedValue>) {
        model.base_on_source_collection_change_finished();

        if self.is_resetting.get() {
            self.ignore_model_changes.set(self.ignore_model_changes.get() - 1);
            self.is_resetting.set(false);
        }
    }
}

impl INotifyPropertyChanged for InternalSelectionModel {
    fn property_changed(&self) -> &Event<str> {
        self.model.property_changed()
    }
}

impl ISelectionModel for InternalSelectionModel {
    fn as_internal_selection_model(&self) -> Option<&InternalSelectionModel> {
        Some(self)
    }

    fn source(&self) -> Option<ItemsSource> {
        self.model.source()
    }

    fn set_source(&self, value: Option<ItemsSource>) {
        self.model.set_source(value);
    }

    fn single_select(&self) -> bool {
        self.model.single_select()
    }

    fn set_single_select(&self, value: bool) {
        self.model.set_single_select(value);
    }

    fn selected_index(&self) -> i32 {
        self.model.selected_index()
    }

    fn set_selected_index(&self, value: i32) {
        self.model.set_selected_index(value);
    }

    fn selected_indexes(&self) -> Rc<dyn IReadOnlySelectionList<i32>> {
        self.model.selected_indexes()
    }

    fn selected_item(&self) -> Option<BoxedValue> {
        ISelectionModel::selected_item(&*self.model)
    }

    fn set_selected_item(&self, value: Option<BoxedValue>) {
        ISelectionModel::set_selected_item(&*self.model, value);
    }

    fn selected_items(&self) -> Rc<dyn IReadOnlySelectionList<Option<BoxedValue>>> {
        ISelectionModel::selected_items(&*self.model)
    }

    fn anchor_index(&self) -> i32 {
        self.model.anchor_index()
    }

    fn set_anchor_index(&self, value: i32) {
        self.model.set_anchor_index(value);
    }

    fn count(&self) -> usize {
        self.model.count()
    }

    fn indexes_changed(&self, handler: Rc<dyn Fn(&SelectionModelIndexesChangedEventArgs)>) -> Rc<dyn IDisposable> {
        ISelectionModel::indexes_changed(&*self.model, handler)
    }

    fn selection_changed(
        &self,
        handler: Rc<dyn Fn(&dyn SelectionModelSelectionChangedEventArgs)>,
    ) -> Rc<dyn IDisposable> {
        ISelectionModel::selection_changed(&*self.model, handler)
    }

    fn lost_selection(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        ISelectionModel::lost_selection(&*self.model, handler)
    }

    fn source_reset(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        ISelectionModel::source_reset(&*self.model, handler)
    }

    fn begin_batch_update(&self) {
        self.model.begin_batch_update();
    }

    fn end_batch_update(&self) {
        self.model.end_batch_update();
    }

    fn is_selected(&self, index: i32) -> bool {
        self.model.is_selected(index)
    }

    fn select(&self, index: i32) {
        self.model.select(index);
    }

    fn deselect(&self, index: i32) {
        self.model.deselect(index);
    }

    fn select_range(&self, start: i32, end: i32) {
        self.model.select_range(start, end);
    }

    fn deselect_range(&self, start: i32, end: i32) {
        self.model.deselect_range(start, end);
    }

    fn select_all(&self) {
        self.model.select_all();
    }

    fn clear(&self) {
        self.model.clear();
    }
}
