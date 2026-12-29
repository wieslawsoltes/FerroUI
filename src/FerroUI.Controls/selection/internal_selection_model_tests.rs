use super::internal_selection_model::KEYS_ASKED;
use super::{ISelectionModel, InternalSelectionModel, WritableSelectedItems};
use crate::items_source::{box_item, items_equal, IItemsList, ItemsChangedHandler, ItemsSource};
use crate::utils::CollectionUtils;
use ferroui_base::collections::FerroList;
use ferroui_base::data::model::INotifyPropertyChanged;
use ferroui_base::utilities::HandlerList;
use ferroui_base::BoxedValue;
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

fn item(value: &str) -> Option<BoxedValue> {
    box_item(&value.to_string())
}

fn items(values: &[&str]) -> Vec<Option<BoxedValue>> {
    values.iter().map(|v| item(v)).collect()
}

fn source(values: &[&str]) -> Option<ItemsSource> {
    Some(ItemsSource::from_strs(values.iter().copied()))
}

fn create_target() -> Rc<InternalSelectionModel> {
    create_target_with(false, None, false)
}

fn create_target_with(single_select: bool, source: Option<ItemsSource>, null_source: bool) -> Rc<InternalSelectionModel> {
    let source = source.or_else(|| if !null_source { self::source(&["foo", "bar", "baz"]) } else { None });

    let result = InternalSelectionModel::new();
    result.set_single_select(single_select);

    ISelectionModel::set_source(&*result, source);
    result
}

#[test]
fn selecting_item_adds_to_writable_selected_items() {
    let target = create_target();

    target.select(0);

    assert_eq!(target.writable_selected_items().to_vec(), items(&["foo"]));
}

#[test]
fn selecting_duplicate_on_model_adds_to_writable_selected_items() {
    let target = create_target_with(false, source(&["foo", "bar", "baz", "foo", "bar", "baz"]), false);

    target.select_range(1, 4);

    assert_eq!(target.writable_selected_items().to_vec(), items(&["bar", "baz", "foo", "bar"]));
}

#[test]
fn deselecting_on_model_removes_selected_item() {
    let target = create_target();

    target.select_range(1, 2);
    target.deselect(1);

    assert_eq!(target.writable_selected_items().to_vec(), items(&["baz"]));
}

#[test]
fn deselecting_duplicate_on_model_removes_selected_item() {
    let target = create_target_with(false, source(&["foo", "bar", "baz", "foo", "bar", "baz"]), false);

    target.select_range(1, 2);
    target.select(4);
    target.deselect(4);

    assert_eq!(target.writable_selected_items().to_vec(), items(&["baz", "bar"]));
}

#[test]
fn adding_to_writable_selected_items_selects_on_model() {
    let target = create_target();

    target.select_range(1, 2);
    target.writable_selected_items().add(item("foo"));

    assert_eq!(target.selected_indexes().to_vec(), vec![0, 1, 2]);
    assert_eq!(target.writable_selected_items().to_vec(), items(&["bar", "baz", "foo"]));
}

#[test]
fn removing_from_writable_selected_items_deselects_on_model() {
    let target = create_target();

    target.select_range(1, 2);
    target.writable_selected_items().remove(&item("baz"));

    assert_eq!(target.selected_indexes().to_vec(), vec![1]);
    assert_eq!(target.writable_selected_items().to_vec(), items(&["bar"]));
}

#[test]
fn replacing_selected_item_updates_model() {
    let target = create_target();

    target.select_range(1, 2);
    target.writable_selected_items().set(0, item("foo"));

    assert_eq!(target.selected_indexes().to_vec(), vec![0, 2]);
    assert_eq!(target.writable_selected_items().to_vec(), items(&["foo", "baz"]));
}

#[test]
fn clearing_writable_selected_items_updates_model() {
    let target = create_target();

    target.writable_selected_items().clear();

    assert!(target.selected_indexes().is_empty());
    assert!(target.writable_selected_items().is_empty());
}

#[test]
fn setting_writable_selected_items_updates_model() {
    let target = create_target();
    let old_items = target.writable_selected_items();

    let new_items: WritableSelectedItems = Rc::new(FerroList::from_items(items(&["foo", "baz"])));
    target.set_writable_selected_items(Some(new_items.clone()));

    assert_eq!(target.selected_indexes().to_vec(), vec![0, 2]);
    assert!(Rc::ptr_eq(&new_items, &target.writable_selected_items()));
    assert!(!Rc::ptr_eq(&old_items, &target.writable_selected_items()));
    assert_eq!(new_items.to_vec(), items(&["foo", "baz"]));
}

#[test]
fn setting_items_to_null_clears_selection() {
    let target = create_target();

    target.select_range(1, 2);
    target.set_writable_selected_items(None);

    assert!(target.selected_indexes().is_empty());
    assert!(target.writable_selected_items().is_empty());
}

#[test]
fn setting_items_to_null_creates_empty_items() {
    let target = create_target();
    let old_items = target.writable_selected_items();

    target.set_writable_selected_items(None);

    // The list is a notifying list of untyped items by its type.
    let new_items: WritableSelectedItems = target.writable_selected_items();
    assert!(!Rc::ptr_eq(&old_items, &new_items));
}

#[test]
fn adds_null_writable_selected_items_when_source_is_null() {
    let target = create_target_with(false, None, true);

    target.select_range(1, 2);
    assert_eq!(target.writable_selected_items().to_vec(), vec![None, None]);
}

#[test]
fn updates_writable_selected_items_when_source_changes_from_null() {
    let target = create_target_with(false, None, true);

    target.select_range(1, 2);
    assert_eq!(target.writable_selected_items().to_vec(), vec![None, None]);

    target.set_source(source(&["foo", "bar", "baz"]));
    assert_eq!(target.writable_selected_items().to_vec(), items(&["bar", "baz"]));
}

#[test]
fn updates_writable_selected_items_when_source_changes_to_null() {
    let target = create_target();

    target.select_range(1, 2);
    assert_eq!(target.writable_selected_items().to_vec(), items(&["bar", "baz"]));

    target.set_source(None);
    assert_eq!(target.writable_selected_items().to_vec(), vec![None, None]);
}

#[test]
fn writable_selected_items_can_be_set_before_source() {
    let target = create_target_with(false, None, true);
    let items_list = Rc::new(FerroList::from_items(["foo", "bar", "baz"].map(str::to_string)));
    let writable_selected_items: WritableSelectedItems = Rc::new(FerroList::from_items(items(&["bar"])));

    target.set_writable_selected_items(Some(writable_selected_items));
    target.set_source(Some(items_list.into()));

    assert_eq!(target.selected_index(), 1);
    assert_eq!(target.writable_selected_items().to_vec(), items(&["bar"]));
}

#[test]
fn restores_selection_on_items_reset() {
    let items_list = Rc::new(ResettingCollection::new(&["foo", "bar", "baz"]));
    let target = create_target_with(false, Some(ItemsSource::new(items_list.clone())), false);

    target.set_selected_index(1);
    items_list.reset(&["baz", "foo", "bar"]);

    assert_eq!(target.selected_index(), 2);
    assert_eq!(target.writable_selected_items().to_vec(), items(&["bar"]));
}

#[test]
fn raises_selection_changed_on_items_reset() {
    let items_list = Rc::new(ResettingCollection::new(&["foo", "bar", "baz"]));
    let target = create_target_with(false, Some(ItemsSource::new(items_list.clone())), false);

    target.set_selected_index(1);

    let changed = Rc::new(RefCell::new(Vec::<String>::new()));

    let c = changed.clone();
    target.property_changed().add(Rc::new(move |name: &str| c.borrow_mut().push(name.to_string())));

    let old_selected_index = target.selected_index();
    let old_selected_item = target.selected_item();

    items_list.reset(&[]);

    assert_ne!(old_selected_index, target.selected_index());
    assert_ne!(old_selected_item, target.selected_item());

    assert_eq!(target.selected_index(), -1);
    assert_eq!(target.selected_item(), None);
    assert!(target.writable_selected_items().is_empty());

    assert!(changed.borrow().iter().any(|name| name == "SelectedIndex"));
    assert!(changed.borrow().iter().any(|name| name == "SelectedItem"));
}

#[test]
fn preserves_selected_item_on_items_reset() {
    let items_list = Rc::new(ResettingCollection::new(&["foo", "bar", "baz"]));
    let target = create_target_with(false, Some(ItemsSource::new(items_list.clone())), false);

    target.set_selected_item(item("foo"));

    assert_eq!(target.selected_index(), 0);

    items_list.reset(&["baz", "foo", "bar"]);

    assert_eq!(target.selected_item(), item("foo"));
    assert_eq!(target.selected_index(), 1);
    assert_eq!(target.writable_selected_items().to_vec(), items(&["foo"]));
}

#[test]
fn preserves_selection_on_source_changed() {
    let target = create_target();

    target.set_selected_index(1);
    target.set_source(source(&["baz", "foo", "bar"]));

    assert_eq!(target.selected_index(), 2);
    assert_eq!(target.writable_selected_items().to_vec(), items(&["bar"]));
}

// Not from the reference tests: the items that leave the selection are found by their place. A list
// somebody else listens to is changed item by item, as in the reference.
#[test]
fn kept_items_are_those_of_a_list_that_tells_of_every_item() {
    // All items are different, or some are equal.
    for (single_select, kinds) in [(false, i32::MAX), (true, i32::MAX), (false, 60), (true, 60), (false, 3)] {
        let source = Rc::new(FerroList::from_items((0..40).map(|item| item % kinds)));
        let [kept, listed, heard] =
            [(); 3].map(|()| create_target_with(single_select, Some(ItemsSource::from(source.clone())), false));
        listed.writable_selected_items();
        heard.writable_selected_items().add_collection_changed(Rc::new(|_| {}));
        let targets = [&kept, &listed, &heard];

        let mut seed = 7u32;
        let mut random = |below: usize| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) as usize % below
        };
        let mut new_items = (40..).map(|item| item % kinds);
        for step in 0..3_000 {
            if source.is_empty() {
                source.add_range(new_items.by_ref().take(30));
            }
            let count = source.count();
            let (at, to) = (random(count), random(count));
            let select = |change: &dyn Fn(&InternalSelectionModel)| targets.iter().for_each(|target| change(target));
            match random(20) {
                0..=2 => select(&|target| target.select(at as i32)),
                3..=4 => select(&|target| target.deselect(at as i32)),
                5..=7 if !single_select => select(&|target| target.select_range(at as i32, to as i32)),
                8 if !single_select => select(&|target| target.deselect_range(at as i32, to as i32)),
                9 if !single_select => select(&|target| target.select_all()),
                10 => select(&|target| target.set_selected_index(at as i32)),
                11 => select(&|target| {
                    target.begin_batch_update();
                    target.deselect(to as i32);
                    target.select(at as i32);
                    target.end_batch_update();
                }),
                12 => source.insert(at, new_items.next().unwrap()),
                13 => source.insert_range(at, new_items.by_ref().take(3)),
                14 => source.remove_at(at),
                15 => source.remove_range(at, (count - at).min(5)),
                16 => source.move_item(at, to),
                17 => source.set(at, new_items.next().unwrap()),
                18 if at < 4 => {
                    let left: Vec<_> = source.to_vec().into_iter().rev().step_by(2).chain(new_items.by_ref().take(5)).collect();
                    source.replace_all(left);
                }
                19 if at < 4 => source.clear(),
                _ => {}
            }

            let expected = heard.items_in_selection_order();
            for target in [&kept, &listed] {
                assert_eq!(target.items_in_selection_order(), expected, "step {step}, single select: {single_select}, {kinds} kinds");
                assert!(target.knows_places() || kinds < i32::MAX);
                if target.knows_places() {
                    assert_eq!(target.items_before_reset(), ISelectionModel::selected_items(&**target).to_vec(), "step {step}");
                }
            }
        }
    }
}

/// An item that counts how often one of its kind is compared.
#[derive(Clone)]
struct ComparedItem(i32, Rc<Cell<usize>>);

impl PartialEq for ComparedItem {
    fn eq(&self, other: &Self) -> bool {
        self.1.set(self.1.get() + 1);
        self.0 == other.0
    }
}

// Not from the reference tests: the second half of a long selection leaves it, as after a click with the shift key in the middle of it.
#[test]
fn items_that_leave_a_long_selection_are_not_compared_with_each_one_that_stays() {
    for is_list_asked_for in [false, true] {
        let compared = Rc::new(Cell::new(0));
        let all = (0..1_000).map(|item| ComparedItem(item, compared.clone()));
        let target = create_target_with(false, Some(ItemsSource::from(Rc::new(FerroList::from_items(all)))), false);
        if is_list_asked_for {
            target.writable_selected_items();
        }
        target.select_all();

        compared.set(0);
        target.deselect_range(500, 999);

        assert!(compared.get() <= 4 * 1_000, "{} comparisons, the list asked for: {is_list_asked_for}", compared.get());
        assert_eq!(500, target.items_in_selection_order().len());
    }
}

// Not from the reference tests: whether an equal item stays before those that leave is looked up once for each item.
#[test]
fn each_item_is_looked_up_once_when_half_of_a_long_selection_leaves() {
    for count in [1_000, 10_000] {
        let all = (0..count).map(|item| format!("Item {item}"));
        let target = create_target_with(false, Some(ItemsSource::from(Rc::new(FerroList::from_items(all)))), false);
        target.select_all();

        KEYS_ASKED.set(0);
        target.deselect_range(count / 2, count - 1);

        assert_eq!(count as usize, KEYS_ASKED.get());
        assert_eq!(count as usize / 2, target.items_in_selection_order().len());
        assert!(target.knows_places());
    }
}

// Not from the reference tests: where equal items stay, those that leave are found in one pass over the list.
#[test]
fn each_item_is_looked_up_once_more_when_half_of_a_long_selection_of_equal_items_leaves() {
    for is_listed in [false, true] {
        for count in [1_000, 10_000] {
            let all = (0..count).map(|item| ["Open", "Closed"][item as usize % 2].to_string());
            let target = create_target_with(false, Some(ItemsSource::from(Rc::new(FerroList::from_items(all)))), false);
            if is_listed {
                target.writable_selected_items();
            }
            target.select_all();
            let last = target.items_in_selection_order().split_off(count as usize / 2);

            KEYS_ASKED.set(0);
            target.deselect_range(count / 2, count - 1);

            assert!(KEYS_ASKED.get() <= 2 * count as usize, "{} keys of {count} items", KEYS_ASKED.get());
            // As many of each kind are in both halves, and the first ones left.
            assert_eq!(last, target.items_in_selection_order());
        }
    }
}

// Not from the reference tests: of equal items that can only be compared one with another the one that was deselected leaves, and not the
// first one. A list somebody else listens to is searched for it, as in the reference.
#[test]
fn of_equal_items_without_a_key_the_one_that_was_deselected_leaves() {
    for is_heard in [false, true] {
        let compared = Rc::new(Cell::new(0));
        let all = [0, 1, 2, 0, 1, 2].map(|item| ComparedItem(item, compared.clone()));
        let target = create_target_with(false, Some(ItemsSource::from(Rc::new(FerroList::from_items(all)))), false);
        if is_heard {
            target.writable_selected_items().add_collection_changed(Rc::new(|_| {}));
        }

        target.select_range(1, 2);
        target.select(4);
        target.deselect(4);

        let number = |item: &Option<BoxedValue>| item.as_ref().and_then(|item| item.downcast_ref::<ComparedItem>()).map(|item| item.0);
        let left: Vec<_> = target.items_in_selection_order().iter().map(number).collect();
        assert_eq!(if is_heard { [Some(2), Some(1)] } else { [Some(1), Some(2)] }, *left);
    }
}

/// A list that only notifies of resets.
struct ResettingCollection {
    items: RefCell<Vec<Option<BoxedValue>>>,
    collection_changed: HandlerList<ItemsChangedHandler>,
}

impl ResettingCollection {
    fn new(values: &[&str]) -> Self {
        Self { items: RefCell::new(items(values)), collection_changed: HandlerList::new() }
    }

    fn reset(&self, values: &[&str]) {
        *self.items.borrow_mut() = items(values);

        for (_, handler) in self.collection_changed.snapshot().iter() {
            handler(&CollectionUtils::RESET_EVENT_ARGS);
        }
    }
}

impl IItemsList for ResettingCollection {
    fn count(&self) -> usize {
        self.items.borrow().len()
    }

    fn get_at(&self, index: usize) -> Option<BoxedValue> {
        self.items.borrow()[index].clone()
    }

    fn index_of(&self, item: &Option<BoxedValue>) -> i32 {
        self.items.borrow().iter().position(|i| items_equal(i, item)).map_or(-1, |i| i as i32)
    }

    fn is_notifying(&self) -> bool {
        true
    }

    fn add_collection_changed(&self, handler: Rc<ItemsChangedHandler>) -> Option<u64> {
        Some(self.collection_changed.add(handler))
    }

    fn remove_collection_changed(&self, token: u64) {
        self.collection_changed.remove(token);
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
