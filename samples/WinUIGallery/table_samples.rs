//! The code behind of WinUI Gallery's `TableViewPage.xaml.cs` (14061eea; see NOTICE.md) in Rust,
//! on the TableView of `ferroui-controls` with its WinUI additions (#558): the items of the five
//! examples (`TableViewSampleItem`, with the validation of its name), the status texts of the
//! basic table, the filter and the groups of the `TableViewSource` of the second example, the
//! status of the edits, and the options of the source's examples (`$(...)`), which are controls
//! of the page here.

use ferroui_base::collections::FerroList;
use ferroui_base::data::core::Value;
use ferroui_base::data::model::{Event, INotifyDataErrorInfo, INotifyPropertyChanged, Model};
use ferroui_base::controls::ResourceKey;
use ferroui_base::media::IBrush;
use ferroui_base::metadata::from_markup_value;
use ferroui_base::{ferro_model, BoxedValue, Ref};
use ferroui_controls::primitives::ToggleButton;
use ferroui_controls::{
    Button, CheckBox, ComboBox, Control, ItemsSource, SelectionMode, TableView, TableViewCellEditEndingEventArgs,
    TableViewDensity, TableViewEditAction, TableViewFrozenEdge, TableViewGridLinesVisibility, TableViewSortDirection,
    TableViewSortedEventArgs, TableViewSource, TextBlock, TextBox, ToggleSwitch,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The source's `TableViewSampleItem`: an id, a name (required: an empty name is a validation
/// error, `INotifyDataErrorInfo`), a category and a value, with the `Status` and `Rating` of the
/// custom columns example.
pub(crate) struct TableViewSampleItem {
    id: i32,
    name: RefCell<String>,
    category: RefCell<String>,
    value: i32,
    property_changed: Event<str>,
    errors_changed: Event<str>,
}

impl TableViewSampleItem {
    pub(crate) fn new(id: i32, name: &str, category: &str, value: i32) -> Rc<Self> {
        Model::new_model(Self {
            id,
            name: RefCell::new(name.to_string()),
            category: RefCell::new(category.to_string()),
            value,
            property_changed: Event::new(),
            errors_changed: Event::new(),
        })
    }

    pub(crate) fn id(&self) -> i32 {
        self.id
    }

    pub(crate) fn name(&self) -> String {
        self.name.borrow().clone()
    }

    fn set_name(&self, value: String) {
        if *self.name.borrow() == value {
            return;
        }
        *self.name.borrow_mut() = value;
        self.property_changed.raise("Name");
        self.errors_changed.raise("Name");
    }

    pub(crate) fn category(&self) -> String {
        self.category.borrow().clone()
    }

    fn set_category(&self, value: String) {
        if *self.category.borrow() == value {
            return;
        }
        *self.category.borrow_mut() = value;
        self.property_changed.raise("Category");
    }

    #[cfg(test)]
    pub(crate) fn value(&self) -> i32 {
        self.value
    }

    /// `Status`: `Paused` for an even id, `Active` otherwise.
    pub(crate) fn status(&self) -> &'static str {
        if self.id % 2 == 0 {
            "Paused"
        } else {
            "Active"
        }
    }

    /// `Rating`: 1 to 5 by the id.
    pub(crate) fn rating(&self) -> f64 {
        f64::from((self.id - 1) % 5 + 1)
    }

    /// The source's `CreateItems`: `Item n` in the categories Alpha, Beta and Gamma in turn.
    pub(crate) fn create_items(count: i32) -> Vec<Rc<Self>> {
        const CATEGORIES: [&str; 3] = ["Alpha", "Beta", "Gamma"];
        const VALUES: [i32; 5] = [25, 80, 50, 100, 10];
        (0..count)
            .map(|index| {
                let index_usize = index as usize;
                Self::new(index + 1, &format!("Item {}", index + 1), CATEGORIES[index_usize % 3], VALUES[index_usize % 5])
            })
            .collect()
    }
}

impl INotifyPropertyChanged for TableViewSampleItem {
    fn property_changed(&self) -> &Event<str> {
        &self.property_changed
    }
}

impl INotifyDataErrorInfo for TableViewSampleItem {
    fn has_errors(&self) -> bool {
        self.name.borrow().trim().is_empty()
    }

    fn get_errors(&self, property_name: Option<&str>) -> Vec<BoxedValue> {
        let for_name = property_name.is_none_or(|name| name.is_empty() || name == "Name");
        if for_name && self.has_errors() {
            vec![Rc::new("Name is required.".to_string()) as BoxedValue]
        } else {
            Vec::new()
        }
    }

    fn errors_changed(&self) -> &Event<str> {
        &self.errors_changed
    }
}

ferro_model!(TableViewSampleItem, |b| b
    .notify_property_changed()
    .notify_data_error_info()
    .read_only::<Value<i32>>("Id", |item| item.id)
    .property::<Value<String>>("Name", |item| item.name(), |item, v| item.set_name(v))
    .property::<Value<String>>("Category", |item| item.category(), |item, v| item.set_category(v))
    .read_only::<Value<i32>>("Value", |item| item.value)
    .read_only::<Value<String>>("Status", |item| item.status().to_string())
    .read_only::<Value<f64>>("Rating", |item| item.rating()));

/// The source's `ObservableCollection` of items.
pub(crate) fn collection(items: Vec<Rc<TableViewSampleItem>>) -> Rc<FerroList<Option<BoxedValue>>> {
    let list = Rc::new(FerroList::new());
    for item in items {
        list.add(Some(item as BoxedValue));
    }
    list
}

/// The item a row of the page holds.
pub(crate) fn sample_item(value: &Option<BoxedValue>) -> Option<&TableViewSampleItem> {
    value.as_ref()?.downcast_ref::<TableViewSampleItem>()
}

/// The source's `BasicItems` (and `CustomColumnItems`, `EditingItems`).
fn basic_items() -> Vec<Rc<TableViewSampleItem>> {
    vec![
        TableViewSampleItem::new(1, "Item 1", "Alpha", 25),
        TableViewSampleItem::new(2, "Item 2", "Beta", 80),
        TableViewSampleItem::new(3, "Item 3", "Gamma", 50),
        TableViewSampleItem::new(4, "Item 4", "Alpha", 100),
        TableViewSampleItem::new(5, "Item 5", "Beta", 10),
    ]
}

pub(crate) fn wire(page_id: &str, root: &Ref<Control>) {
    if page_id == "TableView" {
        wire_basic(root);
        wire_filtering_grouping(root);
        wire_custom_columns(root);
        wire_editing(root);
        wire_presentation(root);
    }
}

/// Calls `changed` with the state of a toggle button now and each time it changes.
fn on_checked(toggle: &ToggleButton, changed: impl Fn(bool) + 'static) {
    changed(toggle.is_checked() == Some(true));
    let weak = toggle.to_ref().downgrade();
    toggle.property_changed(move |change| {
        if change.property() != ToggleButton::is_checked_property().as_property() {
            return;
        }
        if let Some(toggle) = weak.upgrade() {
            changed(toggle.is_checked() == Some(true));
        }
    }).detach();
}

/// Calls `changed` with the selected index of a combo box now and each time it changes.
fn on_selected_index(combo_box: &Ref<ComboBox>, changed: impl Fn(i32) + 'static) {
    changed(combo_box.selected_index());
    let weak = combo_box.downgrade();
    combo_box.selection_changed(move |_, _| {
        if let Some(combo_box) = weak.upgrade() {
            changed(combo_box.selected_index());
        }
    });
}

/// The source's `BasicTable_Sorted` text.
pub(crate) fn sort_status(header: Option<String>, direction: TableViewSortDirection) -> String {
    match direction {
        TableViewSortDirection::None => "Rows are in source order.".to_string(),
        TableViewSortDirection::Ascending => format!("Sorted by {}, ascending.", header.unwrap_or_default()),
        TableViewSortDirection::Descending => format!("Sorted by {}, descending.", header.unwrap_or_default()),
    }
}

/// The source's `BasicTable_SelectionChanged` text.
pub(crate) fn selection_status(item: Option<&TableViewSampleItem>) -> String {
    match item {
        Some(item) => format!("Selected: {} (ID {}).", item.name(), item.id()),
        None => "No row selected.".to_string(),
    }
}

fn wire_basic(root: &Ref<Control>) {
    let table = root.get_control::<TableView>("BasicTable");
    table.set_items_source(Some(ItemsSource::from(collection(basic_items()))));

    let sort_status_text = root.get_control::<TextBlock>("SortStatusText").downgrade();
    table.sorted(move |_, args: &TableViewSortedEventArgs| {
        let header = args.column().header().and_then(|header| header.downcast_ref::<String>().cloned());
        if let Some(text) = sort_status_text.upgrade() {
            text.set_text(Some(&sort_status(header, args.direction())));
        }
    });

    // The source's SelectionMode None: the rows are not selected (FerroUI has no None mode).
    let selectable = Rc::new(Cell::new(true));
    let selection_status_text = root.get_control::<TextBlock>("SelectionStatusText").downgrade();
    let weak_table = table.downgrade();
    {
        let selectable = selectable.clone();
        table.selection_changed(move |_, _| {
            let Some(table) = weak_table.upgrade() else { return };
            if !selectable.get() && table.selected_index() >= 0 {
                table.set_selected_index(-1);
                return;
            }
            let item = table.selected_item();
            if let Some(text) = selection_status_text.upgrade() {
                text.set_text(Some(&selection_status(sample_item(&item))));
            }
        });
    }

    let weak_table = table.downgrade();
    on_checked(&root.get_control::<CheckBox>("BasicCanResize"), move |value| {
        if let Some(table) = weak_table.upgrade() {
            table.set_can_user_resize_columns(value);
        }
    });
    let weak_table = table.downgrade();
    on_checked(&root.get_control::<CheckBox>("BasicFrozen"), move |frozen| {
        if let Some(table) = weak_table.upgrade() {
            let edge = if frozen { TableViewFrozenEdge::Leading } else { TableViewFrozenEdge::None };
            table.columns().get(0).set_frozen_edge(edge);
        }
    });
    let weak_table = table.downgrade();
    on_selected_index(&root.get_control::<ComboBox>("BasicSelectionMode"), move |index| {
        let Some(table) = weak_table.upgrade() else { return };
        selectable.set(index != 2);
        table.set_selection_mode(if index == 1 { SelectionMode::MULTIPLE } else { SelectionMode::SINGLE });
        if index == 2 {
            table.set_selected_index(-1);
        }
    });
}

/// The filter of the second example: the name or the category contains the text, ignoring case.
pub(crate) fn matches_filter(item: &TableViewSampleItem, text: &str) -> bool {
    let text = text.to_lowercase();
    item.name().to_lowercase().contains(&text) || item.category().to_lowercase().contains(&text)
}

fn wire_filtering_grouping(root: &Ref<Control>) {
    let table = root.get_control::<TableView>("FilteringGroupingTable");
    // The source's `_filteringGroupingSource = TableViewSource.From(CreateItems(12))`.
    let source = TableViewSource::from(ItemsSource::from(collection(TableViewSampleItem::create_items(12))));
    table.set_items_source(Some(ItemsSource::from(source.clone())));

    // `FilterBox_TextChanged`.
    let filter_box = root.get_control::<TextBox>("FilterBox");
    let weak_box = filter_box.downgrade();
    let filtered = source.clone();
    filter_box.text_changed(move |_, _| {
        let Some(filter_box) = weak_box.upgrade() else { return };
        let text = filter_box.text().unwrap_or_default().trim().to_string();
        if text.is_empty() {
            filtered.clear_filter();
        } else {
            filtered.filter(move |item| sample_item(item).is_some_and(|item| matches_filter(item, &text)));
        }
    });

    // `GroupByComboBox_SelectionChanged` and `ApplyGrouping`.
    let grouped = source.clone();
    on_selected_index(&root.get_control::<ComboBox>("GroupByComboBox"), move |index| {
        if index == 1 {
            grouped.group_by(|item| sample_item(item).map(|item| Rc::new(item.category()) as BoxedValue));
        } else {
            grouped.clear_group_by();
        }
    });

    // `ExpandAllGroups_Click` and `CollapseAllGroups_Click`.
    let weak_table = table.downgrade();
    root.get_control::<Button>("ExpandAllGroupsButton").click(move |_, _| {
        if let Some(table) = weak_table.upgrade() {
            table.expand_all_groups();
        }
    });
    let weak_table = table.downgrade();
    root.get_control::<Button>("CollapseAllGroupsButton").click(move |_, _| {
        if let Some(table) = weak_table.upgrade() {
            table.collapse_all_groups();
        }
    });
}

fn wire_custom_columns(root: &Ref<Control>) {
    root.get_control::<TableView>("CustomColumnsTable")
        .set_items_source(Some(ItemsSource::from(collection(basic_items()))));
}

/// The status of an edit of the fourth example.
pub(crate) fn edit_status(action: TableViewEditAction, column: Option<String>) -> String {
    let column = column.unwrap_or_default();
    match action {
        TableViewEditAction::Commit => format!("Committing the edit of {column}."),
        TableViewEditAction::Cancel => format!("Cancelled the edit of {column}."),
    }
}

fn wire_editing(root: &Ref<Control>) {
    let table = root.get_control::<TableView>("EditingTable");
    table.set_items_source(Some(ItemsSource::from(collection(basic_items()))));

    let status = root.get_control::<TextBlock>("EditStatusText").downgrade();
    table.cell_edit_ending(move |_, args: &TableViewCellEditEndingEventArgs| {
        let header = args.column().header().and_then(|header| header.downcast_ref::<String>().cloned());
        if let Some(status) = status.upgrade() {
            status.set_text(Some(&edit_status(args.edit_action(), header)));
        }
    });

    let weak_table = table.downgrade();
    on_checked(&root.get_control::<CheckBox>("EditingReadOnly"), move |read_only| {
        if let Some(table) = weak_table.upgrade() {
            table.set_is_read_only(read_only);
        }
    });
}

fn wire_presentation(root: &Ref<Control>) {
    let table = root.get_control::<TableView>("PresentationTable");
    // The source's `PresentationItems`: 1,000 items.
    let items = collection(TableViewSampleItem::create_items(1000));
    table.set_items_source(Some(ItemsSource::from(items.clone())));

    let weak_table = table.downgrade();
    on_selected_index(&root.get_control::<ComboBox>("PresentationDensity"), move |index| {
        if let Some(table) = weak_table.upgrade() {
            table.set_density(match index {
                1 => TableViewDensity::Compact,
                2 => TableViewDensity::Comfortable,
                _ => TableViewDensity::Standard,
            });
        }
    });
    let weak_table = table.downgrade();
    on_selected_index(&root.get_control::<ComboBox>("PresentationGridLines"), move |index| {
        if let Some(table) = weak_table.upgrade() {
            table.set_grid_lines_visibility(match index {
                1 => TableViewGridLinesVisibility::Horizontal,
                2 => TableViewGridLinesVisibility::Vertical,
                3 => TableViewGridLinesVisibility::None,
                _ => TableViewGridLinesVisibility::All,
            });
        }
    });
    // `AlternatingRowBackground="{ThemeResource ...}"`: the subtle secondary fill of the theme.
    let weak_table = table.downgrade();
    on_checked(&root.get_control::<CheckBox>("PresentationAlternating"), move |alternating| {
        let Some(table) = weak_table.upgrade() else { return };
        let brush = alternating
            .then(|| table.try_find_resource(&ResourceKey::from("SubtleFillColorSecondaryBrush"), None))
            .flatten()
            .and_then(|value| from_markup_value::<Rc<dyn IBrush>>(&value));
        table.set_alternating_row_background(brush);
    });
    // `EmptyStateToggle_Toggled`.
    let toggle = root.get_control::<ToggleSwitch>("EmptyStateToggle");
    on_checked(&toggle, move |empty| {
        if empty {
            items.clear();
        } else if items.count() == 0 {
            for item in TableViewSampleItem::create_items(1000) {
                items.add(Some(item as BoxedValue));
            }
        }
    });
}
