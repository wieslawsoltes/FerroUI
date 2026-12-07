//! Port of `Pages/TableViewPage.xaml.cs`: the class of the document
//! `Pages/TableViewPage.xaml`.
//!
//! Not from upstream: the WinUI additions of TableView (#558). The rows are a `TableViewSource`
//! over the countries of the view model, which the filter box filters and the "Group by region"
//! check box groups; the other check boxes freeze the name column and make the name and region
//! cells editable.

use crate::markup::{content_page_class, xaml_class};
use crate::view_models::{Country, TableViewPageViewModel};
use ferroui_base::{ferro_class_info, instantiate, BoxedValue, Ref};
use ferroui_controls::primitives::ToggleButton;
use ferroui_controls::{
    CheckBox, ContentPage, ItemsSource, TableView, TableViewFrozenEdge, TableViewSource, TextBox,
};
use std::rc::Rc;

#[repr(C)]
pub struct TableViewPage {
    base: ContentPage,
}

content_page_class!(TableViewPage);
ferro_class_info!(TableViewPage { new: TableViewPage::new });
xaml_class!(TableViewPage, "/Pages/TableViewPage.xaml");

/// The country an item of the table holds.
fn country(item: &Option<BoxedValue>) -> Option<&Country> {
    let item = item.as_ref()?;
    item.downcast_ref::<Rc<Country>>().map(|country| &**country).or_else(|| item.downcast_ref::<Country>())
}

/// Calls `changed` with the state of a check box now and each time it changes.
fn on_checked(check_box: &Ref<CheckBox>, changed: impl Fn(bool) + 'static) {
    changed(check_box.is_checked() == Some(true));
    let weak = check_box.downgrade();
    check_box.property_changed(move |change| {
        if change.property() != ToggleButton::is_checked_property().as_property() {
            return;
        }
        if let Some(check_box) = weak.upgrade() {
            changed(check_box.is_checked() == Some(true));
        }
    }).detach();
}

impl TableViewPage {
    pub fn construct() -> Self {
        Self { base: ContentPage::construct() }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate(Self::construct());
        this.initialize_component();
        let view_model = TableViewPageViewModel::new();
        this.set_data_context(Some(view_model.clone() as BoxedValue));

        let table = this.find_control::<TableView>("Table").expect("TableViewPage Table");
        let source = TableViewSource::from(ItemsSource::from(view_model.countries()));
        table.set_items_source(Some(ItemsSource::from(source.clone())));

        let check_box = |name: &str| this.find_control::<CheckBox>(name).unwrap_or_else(|| panic!("TableViewPage {name}"));

        let weak = table.downgrade();
        on_checked(&check_box("FreezeNameColumn"), move |frozen| {
            let Some(table) = weak.upgrade() else { return };
            let edge = if frozen { TableViewFrozenEdge::Leading } else { TableViewFrozenEdge::None };
            table.columns().get(0).set_frozen_edge(edge);
        });

        let weak = table.downgrade();
        on_checked(&check_box("EditCells"), move |editable| {
            if let Some(table) = weak.upgrade() {
                table.set_is_read_only(!editable);
            }
        });

        let grouped = source.clone();
        on_checked(&check_box("GroupByRegion"), move |group| {
            if group {
                grouped.group_by(|item| country(item).map(|country| Rc::new(country.region().trim().to_string()) as BoxedValue));
            } else {
                grouped.clear_group_by();
            }
        });

        let filter_box = this.find_control::<TextBox>("FilterBox").expect("TableViewPage FilterBox");
        let weak = filter_box.downgrade();
        filter_box.text_changed(move |_, _| {
            let Some(filter_box) = weak.upgrade() else { return };
            let text = filter_box.text().unwrap_or_default().trim().to_lowercase();
            if text.is_empty() {
                source.clear_filter();
            } else {
                source.filter(move |item| country(item).is_some_and(|country| country.name().to_lowercase().contains(&text)));
            }
        });

        this
    }
}
