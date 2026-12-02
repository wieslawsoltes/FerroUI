//! Tests of the in-place editing of the cells of the table view (WinUI additions,
//! `docs/porting/winui-controls.md`, section 10.11): the first test checks that the defaults keep
//! the upstream (read-only) table view.

use super::table_view_tests::*;
use crate::templates::FuncDataTemplate;
use crate::{
    AssignedBinding, ItemsSource, TableView, TableViewBeginningEditEventArgs, TableViewCell,
    TableViewCellEditEndingEventArgs, TableViewColumn, TableViewEditAction, TableViewTemplateColumn,
    TableViewTextColumn, TextBox,
};
use ferroui_base::data::core::Value;
use ferroui_base::data::model::{Event, INotifyDataErrorInfo, INotifyPropertyChanged, Model};
use ferroui_base::data::{BindingBase, ReflectionBinding};
use ferroui_base::input::{InputElement, Key, KeyEventArgs};
use ferroui_base::{ferro_model, BoxedValue, Ref};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

// ---------------------------------------------------------------------------
// Models
// ---------------------------------------------------------------------------

/// An item with an editable name (which must not be empty) and an editable value.
struct Item {
    id: i32,
    name: RefCell<String>,
    value: Cell<i32>,
    property_changed: Event<str>,
    errors_changed: Event<str>,
}

impl Item {
    fn name(&self) -> String {
        self.name.borrow().clone()
    }

    fn set_name(&self, value: String) {
        *self.name.borrow_mut() = value;
        self.property_changed.raise("Name");
        self.errors_changed.raise("Name");
    }

    fn set_value(&self, value: i32) {
        self.value.set(value);
        self.property_changed.raise("Value");
    }
}

impl INotifyPropertyChanged for Item {
    fn property_changed(&self) -> &Event<str> {
        &self.property_changed
    }
}

impl INotifyDataErrorInfo for Item {
    fn has_errors(&self) -> bool {
        self.name.borrow().is_empty()
    }

    fn get_errors(&self, property_name: Option<&str>) -> Vec<BoxedValue> {
        if property_name == Some("Name") && self.name.borrow().is_empty() {
            vec![Rc::new("The name is required.".to_string()) as BoxedValue]
        } else {
            Vec::new()
        }
    }

    fn errors_changed(&self) -> &Event<str> {
        &self.errors_changed
    }
}

ferro_model!(Item, |b| b
    .notify_property_changed()
    .notify_data_error_info()
    .read_only::<Value<i32>>("Id", |item| item.id)
    .property::<Value<String>>("Name", |item| item.name(), |item, v| item.set_name(v))
    .property::<Value<i32>>("Value", |item| item.value.get(), |item, v| item.set_value(v)));

fn item(id: i32, name: &str, value: i32) -> Rc<Item> {
    Model::new_model(Item {
        id,
        name: RefCell::new(name.to_string()),
        value: Cell::new(value),
        property_changed: Event::new(),
        errors_changed: Event::new(),
    })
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

/// A table of two items with the columns Id (read-only), Name and Value; editable.
fn editable_table(items: &[Rc<Item>]) -> Ref<TableView> {
    let target = create_target(ItemsSource::from_items(items.iter().map(|item| Some(Rc::clone(item) as BoxedValue))));
    let id = text_column("Id");
    id.set_is_read_only(true);
    target.columns().add(id);
    target.columns().add(text_column("Name"));
    target.columns().add(text_column("Value"));
    target.set_is_read_only(false);
    target
}

fn items() -> Vec<Rc<Item>> {
    vec![item(1, "Item 1", 25), item(2, "Item 2", 80)]
}

/// The cell of row `row` and column `column`.
fn cell_at(target: &TableView, row: usize, column: usize) -> Ref<TableViewCell> {
    cell(&get_cells_presenter(&rows(target)[row]), column)
}

fn editor(cell: &TableViewCell) -> Ref<TextBox> {
    cell.content()
        .and_then(|content| crate::Control::from_boxed(&content))
        .and_then(|control| control.cast::<TextBox>())
        .expect("the cell presents a text box")
}

fn key_down(key: Key) -> KeyEventArgs {
    let mut e = KeyEventArgs::new();
    e.set_routed_event(Some(InputElement::key_down_event()));
    e.key = key;
    e
}

// ---------------------------------------------------------------------------
// Defaults
// ---------------------------------------------------------------------------

#[test]
fn winui_editing_additions_default_to_upstream() {
    let _app = start();
    let items = items();
    let target = create_target(ItemsSource::from_items(items.iter().map(|item| Some(Rc::clone(item) as BoxedValue))));
    let name = text_column("Name");
    target.columns().add(name.clone());
    let _root = prepare(&target);

    assert!(target.is_read_only());
    assert!(!target.is_editing());
    assert!(!name.is_read_only());
    assert!(name.cell_editing_template().is_none());
    assert!(!target.commit_edit());
    assert!(!target.cancel_edit());

    // A read-only table does not edit, whatever the gesture.
    let cell = cell_at(&target, 0, 0);
    assert!(!target.begin_edit_cell(&cell));
    target.set_selected_index(0);
    target.raise_event(&key_down(Key::F2));
    assert!(!target.is_editing());
    assert!(!cell.is_editing());
    assert_eq!(content_string(&cell).as_deref(), Some("Item 1"));
}

// ---------------------------------------------------------------------------
// Text cells
// ---------------------------------------------------------------------------

#[test]
fn a_text_cell_is_edited_with_a_text_box_and_commit_writes_the_value() {
    let _app = start();
    let items = items();
    let target = editable_table(&items);
    let _root = prepare(&target);
    let cell = cell_at(&target, 0, 1);

    assert!(target.begin_edit_cell(&cell));
    assert!(target.is_editing());
    assert!(cell.is_editing());
    assert!(cell.pseudo_classes().contains(":editing"));
    let text_box = editor(&cell);
    assert_eq!(text_box.text().as_deref(), Some("Item 1"));

    text_box.set_text(Some("Renamed"));
    assert!(target.commit_edit());
    assert!(!target.is_editing());
    assert!(!cell.is_editing());
    assert!(!cell.pseudo_classes().contains(":editing"));
    assert_eq!(items[0].name(), "Renamed");
    assert_eq!(content_string(&cell).as_deref(), Some("Renamed"));
}

#[test]
fn cancel_discards_the_editor_and_leaves_the_item_unchanged() {
    let _app = start();
    let items = items();
    let target = editable_table(&items);
    let _root = prepare(&target);
    let cell = cell_at(&target, 1, 1);

    assert!(target.begin_edit_cell(&cell));
    editor(&cell).set_text(Some("Changed"));
    assert!(target.cancel_edit());
    assert!(!target.is_editing());
    assert_eq!(items[1].name(), "Item 2");
    assert_eq!(content_string(&cell).as_deref(), Some("Item 2"));
}

#[test]
fn a_value_the_binding_cannot_convert_keeps_the_editor_open() {
    let _app = start();
    let items = items();
    let target = editable_table(&items);
    let _root = prepare(&target);
    let cell = cell_at(&target, 0, 2);

    assert!(target.begin_edit_cell(&cell));
    editor(&cell).set_text(Some("not a number"));
    assert!(!target.commit_edit());
    assert!(target.is_editing());
    assert_eq!(items[0].value.get(), 25);

    // The text box converts to the type of the property.
    editor(&cell).set_text(Some("42"));
    assert!(target.commit_edit());
    assert_eq!(items[0].value.get(), 42);
}

#[test]
fn a_validation_error_of_the_item_keeps_the_editor_open() {
    let _app = start();
    let items = items();
    let target = editable_table(&items);
    let _root = prepare(&target);
    let cell = cell_at(&target, 0, 1);

    assert!(target.begin_edit_cell(&cell));
    editor(&cell).set_text(Some(""));
    assert!(!target.commit_edit());
    assert!(target.is_editing());

    editor(&cell).set_text(Some("Valid"));
    assert!(target.commit_edit());
    assert_eq!(items[0].name(), "Valid");
}

#[test]
fn a_read_only_column_or_a_column_without_an_editor_is_not_edited() {
    let _app = start();
    let items = items();
    let target = editable_table(&items);
    // An upstream column with a binding has no built-in editor.
    let plain = TableViewColumn::new();
    plain.set_binding(bound("Name"));
    target.columns().add(plain);
    let _root = prepare(&target);

    assert!(!target.begin_edit_cell(&cell_at(&target, 0, 0)));
    assert!(!target.begin_edit_cell(&cell_at(&target, 0, 3)));
    assert!(!target.is_editing());
}

#[test]
fn a_cell_editing_template_edits_any_column() {
    let _app = start();
    let items = items();
    let target = editable_table(&items);
    let column = TableViewTemplateColumn::new();
    column.set_cell_template(Some(text_block_template()));
    column.set_cell_editing_template(Some(FuncDataTemplate::new(|_| true, |_, _| Some(TextBox::new().upcast()), false)));
    target.columns().add(column.clone().upcast());
    let _root = prepare(&target);
    let cell = cell_at(&target, 0, 3);

    assert!(target.begin_edit_cell(&cell));
    // The template edits the item of the row.
    let content = cell.content().expect("the item");
    assert!(content.downcast_ref::<Item>().is_some_and(|item| item.id == 1));
    assert!(cell.content_template().is_some_and(|template| Rc::ptr_eq(&template, &column.cell_editing_template().unwrap())));
    assert!(target.commit_edit());
    assert!(cell.content_template().is_some_and(|template| Rc::ptr_eq(&template, &column.cell_template().unwrap())));
}

// ---------------------------------------------------------------------------
// Events
// ---------------------------------------------------------------------------

#[test]
fn beginning_edit_and_cell_edit_ending_can_cancel() {
    let _app = start();
    let items = items();
    let target = editable_table(&items);
    let _root = prepare(&target);
    let cell = cell_at(&target, 0, 1);

    let cancel_begin = Rc::new(Cell::new(true));
    let cancel_end = Rc::new(Cell::new(true));
    let actions = Rc::new(RefCell::new(Vec::new()));
    {
        let cancel_begin = cancel_begin.clone();
        target.beginning_edit(move |_, e: &TableViewBeginningEditEventArgs| {
            assert!(e.item().as_ref().and_then(|item| item.downcast_ref::<Item>()).is_some_and(|item| item.id == 1));
            e.set_cancel(cancel_begin.get());
        });
        let cancel_end = cancel_end.clone();
        let actions = actions.clone();
        target.cell_edit_ending(move |_, e: &TableViewCellEditEndingEventArgs| {
            actions.borrow_mut().push(e.edit_action());
            e.set_cancel(cancel_end.get());
        });
    }

    assert!(!target.begin_edit_cell(&cell));
    assert!(!target.is_editing());

    cancel_begin.set(false);
    assert!(target.begin_edit_cell(&cell));
    editor(&cell).set_text(Some("Vetoed"));
    assert!(!target.commit_edit());
    assert!(!target.cancel_edit());
    assert!(target.is_editing());
    assert_eq!(items[0].name(), "Item 1");

    cancel_end.set(false);
    assert!(target.commit_edit());
    assert_eq!(items[0].name(), "Vetoed");
    assert_eq!(
        actions.borrow().as_slice(),
        [TableViewEditAction::Commit, TableViewEditAction::Cancel, TableViewEditAction::Commit]
    );
}

// ---------------------------------------------------------------------------
// Keyboard and state
// ---------------------------------------------------------------------------

#[test]
fn enter_commits_and_escape_cancels() {
    let _app = start();
    let items = items();
    let target = editable_table(&items);
    let _root = prepare(&target);
    let cell = cell_at(&target, 0, 1);

    assert!(target.begin_edit_cell(&cell));
    editor(&cell).set_text(Some("Escaped"));
    cell.raise_event(&key_down(Key::Escape));
    assert!(!target.is_editing());
    assert_eq!(items[0].name(), "Item 1");

    assert!(target.begin_edit_cell(&cell));
    editor(&cell).set_text(Some("Entered"));
    cell.raise_event(&key_down(Key::Enter));
    assert!(!target.is_editing());
    assert_eq!(items[0].name(), "Entered");
}

#[test]
fn f2_edits_the_first_editable_cell_of_the_selected_row() {
    let _app = start();
    let items = items();
    let target = editable_table(&items);
    let _root = prepare(&target);

    target.set_selected_index(1);
    target.raise_event(&key_down(Key::F2));
    assert!(target.is_editing());
    // The Id column is read-only: the Name cell is edited.
    assert!(cell_at(&target, 1, 1).is_editing());
}

#[test]
fn editing_another_cell_commits_the_open_edit() {
    let _app = start();
    let items = items();
    let target = editable_table(&items);
    let _root = prepare(&target);
    let first = cell_at(&target, 0, 1);
    let second = cell_at(&target, 1, 1);

    assert!(target.begin_edit_cell(&first));
    editor(&first).set_text(Some("First"));
    assert!(target.begin_edit_cell(&second));
    assert!(!first.is_editing());
    assert!(second.is_editing());
    assert_eq!(items[0].name(), "First");
}

#[test]
fn a_table_made_read_only_cancels_the_open_edit() {
    let _app = start();
    let items = items();
    let target = editable_table(&items);
    let _root = prepare(&target);
    let cell = cell_at(&target, 0, 1);

    assert!(target.begin_edit_cell(&cell));
    editor(&cell).set_text(Some("Dropped"));
    target.set_is_read_only(true);
    assert!(!target.is_editing());
    assert!(!cell.is_editing());
    assert_eq!(items[0].name(), "Item 1");
    // The value is presented again.
    assert!(cell.content().is_some_and(|content| content.downcast_ref::<String>().is_some()));
}
