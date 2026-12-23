//! The TableView page: the five source examples on the TableView of `ferroui-controls` with its
//! WinUI additions (#558), wired by `table_samples.rs`.

use crate::table_samples::{
    edit_status, matches_filter, sample_item, selection_status, sort_status, TableViewSampleItem,
};
use crate::{examples, tests::start};
use ferroui_base::data::model::INotifyDataErrorInfo;
use ferroui_base::interactivity::RoutedEventArgs;
use ferroui_base::Ref;
use ferroui_controls::{
    Button, CheckBox, ComboBox, Control, IItemsList, TableView, TableViewDensity, TableViewEditAction,
    TableViewFrozenEdge, TableViewGridLinesVisibility, TableViewGroupInfo, TableViewSortDirection, TableViewSource,
    TextBlock, ToggleSwitch,
};

fn click(button: &Button) {
    button.raise_event(&RoutedEventArgs::with_event(Button::click_event()));
}

fn page() -> Ref<Control> {
    examples::create(examples::find("TableView").unwrap()).unwrap()
}

/// The entries a list presents: `"[<key> <count>]"` for a group, the name of an item.
fn entries(list: &dyn IItemsList) -> Vec<String> {
    (0..list.count())
        .map(|index| {
            let value = list.get_at(index);
            match TableViewGroupInfo::from_item(&value) {
                Some(group) => format!("[{} {}]", group.key_text(), group.item_count()),
                None => sample_item(&value).map(|item| item.name()).unwrap_or_default(),
            }
        })
        .collect()
}

#[test]
fn the_sample_items_are_the_items_of_the_source() {
    let items = TableViewSampleItem::create_items(12);
    assert_eq!(items.len(), 12);
    assert_eq!((items[0].id(), items[0].name(), items[0].category(), items[0].value()), (1, "Item 1".into(), "Alpha".into(), 25));
    assert_eq!((items[4].category(), items[4].value()), ("Beta".into(), 10));
    assert_eq!((items[1].status(), items[2].status()), ("Paused", "Active"));
    assert_eq!((items[0].rating(), items[5].rating()), (1.0, 1.0));
    assert!(matches_filter(&items[1], "item 2"));
    assert!(matches_filter(&items[0], "ALPHA"));
    assert!(!matches_filter(&items[1], "Alpha"));
}

#[test]
fn the_status_texts_are_the_texts_of_the_source() {
    assert_eq!(sort_status(Some("Name".into()), TableViewSortDirection::Ascending), "Sorted by Name, ascending.");
    assert_eq!(sort_status(Some("Value".into()), TableViewSortDirection::Descending), "Sorted by Value, descending.");
    assert_eq!(sort_status(None, TableViewSortDirection::None), "Rows are in source order.");
    let item = TableViewSampleItem::new(3, "Item 3", "Gamma", 50);
    assert_eq!(selection_status(Some(&item)), "Selected: Item 3 (ID 3).");
    assert_eq!(selection_status(None), "No row selected.");
    assert_eq!(edit_status(TableViewEditAction::Cancel, Some("Name".into())), "Cancelled the edit of Name.");
}

#[test]
fn an_empty_name_is_a_validation_error_of_the_item() {
    let item = TableViewSampleItem::new(1, "Item 1", "Alpha", 25);
    assert!(!item.has_errors());
    assert!(item.get_errors(Some("Name")).is_empty());
    let unnamed = TableViewSampleItem::new(2, " ", "Beta", 80);
    assert!(unnamed.has_errors());
    assert_eq!(unnamed.get_errors(Some("Name")).len(), 1);
    assert!(unnamed.get_errors(Some("Category")).is_empty());
}

#[test]
fn table_view_page_presents_the_basic_table() {
    let _application = start();
    let root = page();
    let table = root.get_control::<TableView>("BasicTable");
    assert_eq!(table.items_view().count(), 5);
    assert!(table.can_user_sort_columns());
    assert!(table.is_read_only());
    let id = table.columns().get(0);
    assert_eq!(id.frozen_edge(), TableViewFrozenEdge::Leading);
    assert_eq!(id.can_sort(), Some(false));

    // The Sorted status.
    let name = table.columns().get(1);
    table.sort(&name, TableViewSortDirection::Descending);
    assert_eq!(root.get_control::<TextBlock>("SortStatusText").text().as_deref(), Some("Sorted by Name, descending."));
    table.sort(&name, TableViewSortDirection::None);
    assert_eq!(root.get_control::<TextBlock>("SortStatusText").text().as_deref(), Some("Rows are in source order."));

    // The selection status.
    table.set_selected_index(1);
    assert_eq!(root.get_control::<TextBlock>("SelectionStatusText").text().as_deref(), Some("Selected: Item 2 (ID 2)."));

    // The options.
    root.get_control::<CheckBox>("BasicFrozen").set_is_checked(Some(false));
    assert_eq!(id.frozen_edge(), TableViewFrozenEdge::None);
    root.get_control::<CheckBox>("BasicCanResize").set_is_checked(Some(false));
    assert!(!table.can_user_resize_columns());
    root.get_control::<ComboBox>("BasicSelectionMode").set_selected_index(2);
    assert_eq!(table.selected_index(), -1);
    table.set_selected_index(0);
    assert_eq!(table.selected_index(), -1);
}

#[test]
fn table_view_page_filters_and_groups_the_rows() {
    let _application = start();
    let root = page();
    let table = root.get_control::<TableView>("FilteringGroupingTable");
    let items_source = table.items_source().expect("the items source");
    let source = items_source.downcast_ref::<TableViewSource>().expect("a TableViewSource");

    // Grouped by category at first (SelectedIndex 1 of the source).
    assert!(source.is_grouped());
    let all = entries(source);
    assert_eq!(all.len(), 15);
    assert_eq!(&all[..5], ["[Alpha 4]", "Item 1", "Item 4", "Item 7", "Item 10"]);

    // The filter of the text box.
    source.filter(|item| sample_item(item).is_some_and(|item| matches_filter(item, "item 1")));
    assert_eq!(entries(source), ["[Alpha 2]", "Item 1", "Item 10", "[Beta 1]", "Item 11", "[Gamma 1]", "Item 12"]);
    source.clear_filter();

    // Collapse all and expand all.
    click(&root.get_control::<Button>("CollapseAllGroupsButton"));
    assert_eq!(entries(source), ["[Alpha 4]", "[Beta 4]", "[Gamma 4]"]);
    click(&root.get_control::<Button>("ExpandAllGroupsButton"));
    assert_eq!(entries(source).len(), 15);

    // Group by None.
    root.get_control::<ComboBox>("GroupByComboBox").set_selected_index(0);
    assert!(!source.is_grouped());
    assert_eq!(entries(source).len(), 12);
}

#[test]
fn table_view_page_presents_the_custom_editing_and_presentation_tables() {
    let _application = start();
    let root = page();

    let custom = root.get_control::<TableView>("CustomColumnsTable");
    assert_eq!(custom.items_view().count(), 5);
    assert_eq!(custom.grid_lines_visibility(), TableViewGridLinesVisibility::None);
    assert_eq!(custom.columns().get(1).sort_member_path().as_deref(), Some("Name"));

    let editing = root.get_control::<TableView>("EditingTable");
    assert!(!editing.is_read_only());
    assert!(editing.columns().get(0).is_read_only());
    root.get_control::<CheckBox>("EditingReadOnly").set_is_checked(Some(true));
    assert!(editing.is_read_only());

    let presentation = root.get_control::<TableView>("PresentationTable");
    assert_eq!(presentation.items_view().count(), 1000);
    root.get_control::<ComboBox>("PresentationDensity").set_selected_index(1);
    assert_eq!(presentation.density(), TableViewDensity::Compact);
    root.get_control::<ComboBox>("PresentationGridLines").set_selected_index(3);
    assert_eq!(presentation.grid_lines_visibility(), TableViewGridLinesVisibility::None);
    root.get_control::<ToggleSwitch>("EmptyStateToggle").set_is_checked(Some(true));
    assert_eq!(presentation.items_view().count(), 0);
    root.get_control::<ToggleSwitch>("EmptyStateToggle").set_is_checked(Some(false));
    assert_eq!(presentation.items_view().count(), 1000);
}
