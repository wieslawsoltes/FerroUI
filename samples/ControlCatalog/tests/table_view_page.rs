//! Tests of the table view page: the WinUI additions of TableView (#558) the page wires.
//!
//! Not ports: the upstream sample has no tests.

use super::support::*;
use crate::pages::TableViewPage;
use ferroui_base::threading::Dispatcher;
use ferroui_base::Ref;
use ferroui_controls::{
    CheckBox, Control, IItemsList, TableView, TableViewFrozenEdge, TableViewGroupInfo, TableViewSource, TextBox, Window,
};

fn show(page: &Ref<TableViewPage>) -> Ref<Window> {
    let window = Window::new();
    window.set_width(1100.0);
    window.set_height(800.0);
    window.set_content(Some(Control::boxed(page.clone())));
    window.show();
    run_jobs();
    window
}

fn run_jobs() {
    Dispatcher::ui_thread().run_jobs(None);
}

fn check(page: &Ref<TableViewPage>, name: &str, value: bool) {
    page.get_control::<CheckBox>(name).set_is_checked(Some(value));
    run_jobs();
}

/// The number of groups and of rows the source presents.
fn counts(source: &TableViewSource) -> (usize, usize) {
    let groups = (0..source.count()).filter(|&index| TableViewGroupInfo::from_item(&source.get_at(index)).is_some()).count();
    (groups, source.count() - groups)
}

#[test]
fn the_page_freezes_edits_groups_and_filters_the_countries() {
    let _app = start_catalog_application();
    let page = TableViewPage::new();
    let window = show(&page);
    let table = page.get_control::<TableView>("Table");
    let items_source = table.items_source().expect("the items source");
    let source = items_source.downcast_ref::<TableViewSource>().expect("a TableViewSource");

    // The defaults of the page: sortable, nothing frozen, read-only, not grouped.
    assert!(table.can_user_sort_columns());
    assert_eq!(table.columns().get(0).frozen_edge(), TableViewFrozenEdge::None);
    assert!(table.is_read_only());
    assert_eq!(counts(source), (0, 226));

    check(&page, "FreezeNameColumn", true);
    assert_eq!(table.columns().get(0).frozen_edge(), TableViewFrozenEdge::Leading);
    check(&page, "EditCells", true);
    assert!(!table.is_read_only());
    check(&page, "SortColumns", false);
    assert!(!table.can_user_sort_columns());

    check(&page, "GroupByRegion", true);
    let (groups, rows) = counts(source);
    assert!(groups > 5, "the regions: {groups}");
    assert_eq!(rows, 226);

    page.get_control::<TextBox>("FilterBox").set_text(Some("united"));
    run_jobs();
    let (groups, rows) = counts(source);
    // United Arab Emirates, United Kingdom, United States.
    assert_eq!(rows, 3);
    assert_eq!(groups, 3);

    check(&page, "GroupByRegion", false);
    page.get_control::<TextBox>("FilterBox").set_text(Some(""));
    run_jobs();
    assert_eq!(counts(source), (0, 226));
    window.close();
}
