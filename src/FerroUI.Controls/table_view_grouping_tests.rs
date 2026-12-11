//! Tests of the filtering and the grouping of a [`TableViewSource`] and of the group headers of
//! the table view (WinUI additions, `docs/porting/winui-controls.md`, section 10.21): the first
//! test checks that the defaults keep the upstream table view.

use super::table_view_tests::*;
use crate::{
    AssignedBinding, IItemsList, ItemsSource, TableView, TableViewColumn, TableViewGroupHeader, TableViewGroupInfo,
    TableViewSortDirection, TableViewSource, TableViewTextColumn,
};
use ferroui_base::data::core::Value;
use ferroui_base::data::model::Model;
use ferroui_base::data::{BindingBase, ReflectionBinding};
use ferroui_base::input::{InputElement, Key, KeyEventArgs};
use ferroui_base::{ferro_model, BoxedValue, Ref};
use std::rc::Rc;

// ---------------------------------------------------------------------------
// Models
// ---------------------------------------------------------------------------

struct Item {
    id: i32,
    category: String,
}

ferro_model!(Item, |b| b
    .read_only::<Value<i32>>("Id", |item| item.id)
    .read_only::<Value<String>>("Category", |item| item.category.clone()));

fn item(id: i32, category: &str) -> Rc<Item> {
    Model::new_model(Item { id, category: category.to_string() })
}

/// The items of the gallery's example: ids 1 to 6, categories Alpha, Beta, Gamma in turn.
fn items() -> Vec<Rc<Item>> {
    let categories = ["Alpha", "Beta", "Gamma"];
    (1..=6).map(|id| item(id, categories[(id as usize - 1) % 3])).collect()
}

fn source_of(items: &[Rc<Item>]) -> ItemsSource {
    ItemsSource::from_items(items.iter().map(|item| Some(Rc::clone(item) as BoxedValue)))
}

fn of(value: &Option<BoxedValue>) -> &Item {
    value.as_ref().and_then(|value| value.downcast_ref::<Item>()).expect("an item of the test")
}

fn category(value: &Option<BoxedValue>) -> Option<BoxedValue> {
    Some(Rc::new(of(value).category.clone()) as BoxedValue)
}

/// The entries of a list: `"#<id>"` for an item, `"[<key> <count>]"` for a group.
fn entries(list: &dyn IItemsList) -> Vec<String> {
    (0..list.count())
        .map(|index| {
            let value = list.get_at(index);
            match TableViewGroupInfo::from_item(&value) {
                Some(group) => format!("[{} {}]", group.key_text(), group.item_count()),
                None => format!("#{}", of(&value).id),
            }
        })
        .collect()
}

fn bound(path: &str) -> Option<AssignedBinding> {
    let binding: Rc<dyn BindingBase> = ReflectionBinding::new(path);
    Some(AssignedBinding::new(binding))
}

fn text_column(path: &str) -> Ref<TableViewColumn> {
    let column = TableViewTextColumn::new();
    column.set_binding(bound(path));
    column.upcast()
}

fn grouped_table(view: &Rc<TableViewSource>) -> Ref<TableView> {
    let target = create_target(ItemsSource::from(view.clone()));
    target.columns().add(text_column("Id"));
    target.columns().add(text_column("Category"));
    target
}

fn enter_key_down() -> KeyEventArgs {
    let mut e = KeyEventArgs::new();
    e.set_routed_event(Some(InputElement::key_down_event()));
    e.key = Key::Enter;
    e
}

fn group_headers(target: &TableView) -> Vec<Ref<TableViewGroupHeader>> {
    target.get_realized_containers().into_iter().filter_map(|container| container.cast::<TableViewGroupHeader>()).collect()
}

// ---------------------------------------------------------------------------
// Defaults
// ---------------------------------------------------------------------------

#[test]
fn winui_filtering_and_grouping_additions_default_to_upstream() {
    let _app = start();
    let items = items();
    let view = TableViewSource::from(source_of(&items));

    assert!(!view.is_filtered());
    assert!(!view.is_grouped());
    assert!(view.groups().is_empty());
    assert_eq!(entries(&*view), ["#1", "#2", "#3", "#4", "#5", "#6"]);
    assert_eq!(view.source_index(2), Some(2));

    let target = create_target(source_of(&items));
    assert!(target.group_header_template().is_none());
    // Without a grouped TableViewSource, expanding and collapsing do nothing.
    target.expand_all_groups();
    target.collapse_all_groups();
}

// ---------------------------------------------------------------------------
// Filtering
// ---------------------------------------------------------------------------

#[test]
fn filter_presents_the_items_the_predicate_accepts_and_clear_filter_all_of_them() {
    let _app = start();
    let view = TableViewSource::from(source_of(&items()));

    view.filter(|value| of(value).id % 2 == 0);
    assert!(view.is_filtered());
    assert_eq!(entries(&*view), ["#2", "#4", "#6"]);
    assert_eq!(view.source_index(1), Some(3));

    // A second filter replaces the first.
    view.filter(|value| of(value).id > 4);
    assert_eq!(entries(&*view), ["#5", "#6"]);

    view.clear_filter();
    assert!(!view.is_filtered());
    assert_eq!(entries(&*view), ["#1", "#2", "#3", "#4", "#5", "#6"]);
}

#[test]
fn a_filter_raises_a_reset() {
    let _app = start();
    let view = TableViewSource::from(source_of(&items()));
    let resets = Rc::new(std::cell::Cell::new(0));
    let counter = resets.clone();
    view.add_collection_changed(Rc::new(move |_| counter.set(counter.get() + 1)));

    view.filter(|value| of(value).id == 1);
    view.clear_filter();
    // Clearing an absent filter changes nothing.
    view.clear_filter();
    assert_eq!(resets.get(), 2);
}

// ---------------------------------------------------------------------------
// Grouping
// ---------------------------------------------------------------------------

#[test]
fn group_by_presents_each_group_before_its_items_in_the_order_of_their_first_item() {
    let _app = start();
    let view = TableViewSource::from(source_of(&items()));

    view.group_by(category);
    assert!(view.is_grouped());
    assert_eq!(entries(&*view), ["[Alpha 2]", "#1", "#4", "[Beta 2]", "#2", "#5", "[Gamma 2]", "#3", "#6"]);
    assert_eq!(view.source_index(0), None);
    assert_eq!(view.source_index(1), Some(0));

    let groups = view.groups();
    assert_eq!(groups.len(), 3);
    let alpha = &groups[0];
    assert_eq!(alpha.key_text(), "Alpha");
    assert_eq!(alpha.item_count_text(), "2");
    assert_eq!(alpha.level(), 0);
    assert!(alpha.is_expanded());
    assert!(alpha.is_expandable());

    view.clear_group_by();
    assert!(!view.is_grouped());
    assert_eq!(entries(&*view), ["#1", "#2", "#3", "#4", "#5", "#6"]);
}

#[test]
fn the_filter_runs_before_the_groups_and_an_empty_group_is_not_presented() {
    let _app = start();
    let view = TableViewSource::from(source_of(&items()));

    view.group_by(category).filter(|value| of(value).category != "Beta" && of(value).id != 6);
    assert_eq!(entries(&*view), ["[Alpha 2]", "#1", "#4", "[Gamma 1]", "#3"]);
}

#[test]
fn group_by_with_identity_buckets_the_items_by_the_identity() {
    let _app = start();
    let view = TableViewSource::from(source_of(&items()));

    // Two categories, one identity: one group, whose key is the key of its first item.
    view.group_by_with_identity(category, |value| if of(value).category == "Gamma" { "G".into() } else { "AB".into() });
    assert_eq!(entries(&*view), ["[Alpha 4]", "#1", "#2", "#4", "#5", "[Gamma 2]", "#3", "#6"]);
}

#[test]
#[should_panic(expected = "has no built-in identity")]
fn group_by_panics_for_a_key_without_a_built_in_identity() {
    let _app = start();
    let view = TableViewSource::from(source_of(&items()));
    // The item itself is an object: it needs an identity selector.
    view.group_by(|value| value.clone());
}

#[test]
#[should_panic(expected = "is empty")]
fn group_by_panics_for_an_empty_key() {
    let _app = start();
    let view = TableViewSource::from(source_of(&items()));
    view.group_by(|_| Some(Rc::new(String::new()) as BoxedValue));
}

#[test]
fn the_expansion_of_a_group_is_kept_by_identity() {
    let _app = start();
    let view = TableViewSource::from(source_of(&items()));
    view.group_by(category);
    let beta = view.groups()[1].clone();

    view.toggle_group(&beta);
    assert!(!beta.is_expanded());
    assert_eq!(entries(&*view), ["[Alpha 2]", "#1", "#4", "[Beta 2]", "[Gamma 2]", "#3", "#6"]);

    // A filter builds the groups again: Beta stays collapsed, and keeps its info object.
    view.filter(|value| of(value).id != 4);
    assert_eq!(entries(&*view), ["[Alpha 1]", "#1", "[Beta 2]", "[Gamma 2]", "#3", "#6"]);
    assert!(Ref::ptr_eq(&view.groups()[1], &beta));

    // Collapsing all changes the default and forgets the toggled groups.
    view.collapse_all_groups();
    assert_eq!(entries(&*view), ["[Alpha 1]", "[Beta 2]", "[Gamma 2]"]);
    view.toggle_group(&view.groups()[0]);
    assert_eq!(entries(&*view), ["[Alpha 1]", "#1", "[Beta 2]", "[Gamma 2]"]);

    view.expand_all_groups();
    assert_eq!(entries(&*view), ["[Alpha 1]", "#1", "[Beta 2]", "#2", "#5", "[Gamma 2]", "#3", "#6"]);
}

#[test]
fn a_change_of_a_notifying_source_builds_the_groups_again() {
    let _app = start();
    let list = Rc::new(ferroui_base::collections::FerroList::<Option<BoxedValue>>::new());
    for item in items().into_iter().take(3) {
        list.add(Some(item as BoxedValue));
    }
    let view = TableViewSource::from(ItemsSource::from(list.clone()));
    view.group_by(category);
    assert_eq!(entries(&*view), ["[Alpha 1]", "#1", "[Beta 1]", "#2", "[Gamma 1]", "#3"]);

    list.add(Some(item(7, "Delta") as BoxedValue));
    list.remove_at(1);
    assert_eq!(entries(&*view), ["[Alpha 1]", "#1", "[Gamma 1]", "#3", "[Delta 1]", "#7"]);
}

// ---------------------------------------------------------------------------
// The table
// ---------------------------------------------------------------------------

#[test]
fn the_table_sorts_the_items_within_each_group() {
    let _app = start();
    let view = TableViewSource::from(source_of(&items()));
    view.group_by(category);
    let target = grouped_table(&view);
    let _root = prepare(&target);
    let id = target.columns().get(0);

    target.sort(&id, TableViewSortDirection::Descending);
    assert_eq!(entries(&*view), ["[Alpha 2]", "#4", "#1", "[Beta 2]", "#5", "#2", "[Gamma 2]", "#6", "#3"]);

    target.clear_sort();
    assert_eq!(entries(&*view), ["[Alpha 2]", "#1", "#4", "[Beta 2]", "#2", "#5", "[Gamma 2]", "#3", "#6"]);
}

#[test]
fn the_table_presents_each_group_with_a_group_header() {
    let _app = start();
    let view = TableViewSource::from(source_of(&items()));
    view.group_by(category);
    let target = grouped_table(&view);
    let _root = prepare_with(&target, 300.0, 1000.0);

    let headers = group_headers(&target);
    assert_eq!(headers.len(), 3);
    let first = &headers[0];
    let group = first.group().expect("the header presents a group");
    assert_eq!(group.key_text(), "Alpha");
    assert!(first.is_expanded());
    assert!(first.pseudo_classes().contains(":expanded"));
    // Without a GroupHeaderTemplate the header presents the text of the key.
    let content = first.content().and_then(|content| content.downcast_ref::<String>().cloned());
    assert_eq!(content.as_deref(), Some("Alpha"));
    // The rows are the other containers.
    assert_eq!(target.get_realized_containers().len(), 9);

    target.collapse_all_groups();
    layout(&target);
    let headers = group_headers(&target);
    assert_eq!(headers.len(), 3);
    assert_eq!(target.get_realized_containers().len(), 3);
    assert!(headers.iter().all(|header| !header.is_expanded() && !header.pseudo_classes().contains(":expanded")));

    target.expand_all_groups();
    layout(&target);
    assert_eq!(target.get_realized_containers().len(), 9);
}

#[test]
fn a_toggle_request_of_a_header_toggles_its_group_unless_it_is_handled() {
    let _app = start();
    let view = TableViewSource::from(source_of(&items()));
    view.group_by(category);
    let target = grouped_table(&view);
    let _root = prepare_with(&target, 300.0, 1000.0);

    let handled = Rc::new(std::cell::Cell::new(true));
    let keys = Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    {
        let handled = handled.clone();
        let keys = keys.clone();
        target.add_handler(TableViewGroupHeader::toggle_requested_event(), move |_, e| {
            let key = e.group_key().as_ref().and_then(|key| key.downcast_ref::<String>().cloned());
            keys.borrow_mut().push(key.unwrap_or_default());
            e.set_handled(handled.get());
        });
    }

    let beta = group_headers(&target)[1].clone();
    target.toggle_group(&beta.group().expect("a group"));
    assert!(!view.groups()[1].is_expanded());
    target.toggle_group(&view.groups()[1]);
    assert!(view.groups()[1].is_expanded());
    // The toggles reset the rows; the headers are realized again by the next layout.
    layout(&target);

    // The keyboard: Enter on a header raises ToggleRequested; a handled request changes nothing.
    let header = group_headers(&target)[1].clone();
    header.raise_event(&enter_key_down());
    assert_eq!(keys.borrow().as_slice(), ["Beta"]);
    assert!(view.groups()[1].is_expanded());

    handled.set(false);
    let header = group_headers(&target)[1].clone();
    header.raise_event(&enter_key_down());
    assert!(!view.groups()[1].is_expanded());
}
