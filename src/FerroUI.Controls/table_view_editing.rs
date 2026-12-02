//! The in-place editing of the cells of a [`TableView`](crate::TableView), a WinUI addition
//! (WinUI's tabular `TableViewEditAction`, `TableViewBeginningEditEventArgs` and
//! `TableViewCellEditEndingEventArgs`; `docs/porting/winui-controls.md`, section 10.11).

use crate::TableViewColumn;
use ferroui_base::interactivity::{RoutedEvent, RoutedEventArgs};
use ferroui_base::{ferro_markup_enum, ferro_routed_event_args, BoxedValue, Ref};
use std::cell::Cell;

/// How the edit of a cell is closed (WinUI's `TableViewEditAction`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum TableViewEditAction {
    /// The edited value is written to the item.
    #[default]
    Commit = 0,
    /// The editor is discarded; the item is not changed.
    Cancel = 1,
}

ferro_markup_enum!(TableViewEditAction { Commit, Cancel }, { namespace: "FerroUI.Controls" });

/// Provides data for the `BeginningEdit` event of a [`TableView`](crate::TableView) (WinUI's
/// `TableViewBeginningEditEventArgs`): the item and the column of the cell; setting
/// [`cancel`](Self::set_cancel) keeps the cell from being edited.
#[derive(Clone)]
pub struct TableViewBeginningEditEventArgs {
    base: RoutedEventArgs,
    item: Option<BoxedValue>,
    column: Ref<TableViewColumn>,
    cancel: Cell<bool>,
}

ferro_routed_event_args!(TableViewBeginningEditEventArgs: RoutedEventArgs);

impl TableViewBeginningEditEventArgs {
    /// Creates args for a routed event, the item and the column of a cell.
    pub fn new<T: ?Sized>(
        routed_event: Option<&RoutedEvent<T>>,
        item: Option<BoxedValue>,
        column: Ref<TableViewColumn>,
    ) -> Self {
        let base = RoutedEventArgs::new();
        base.set_routed_event(routed_event);
        Self { base, item, column, cancel: Cell::new(false) }
    }

    /// The item of the row of the cell.
    pub fn item(&self) -> &Option<BoxedValue> {
        &self.item
    }

    /// The column of the cell.
    pub fn column(&self) -> &Ref<TableViewColumn> {
        &self.column
    }

    /// Gets or sets whether the edit is not begun.
    pub fn cancel(&self) -> bool {
        self.cancel.get()
    }

    pub fn set_cancel(&self, value: bool) {
        self.cancel.set(value);
    }
}

/// Provides data for the `CellEditEnding` event of a [`TableView`](crate::TableView) (WinUI's
/// `TableViewCellEditEndingEventArgs`): the item and the column of the cell and how the edit is
/// closed; setting [`cancel`](Self::set_cancel) keeps the editor open. The event is raised before
/// the value is written, and the table reads `cancel` when the handlers return.
#[derive(Clone)]
pub struct TableViewCellEditEndingEventArgs {
    base: RoutedEventArgs,
    item: Option<BoxedValue>,
    column: Ref<TableViewColumn>,
    edit_action: TableViewEditAction,
    cancel: Cell<bool>,
}

ferro_routed_event_args!(TableViewCellEditEndingEventArgs: RoutedEventArgs);

impl TableViewCellEditEndingEventArgs {
    /// Creates args for a routed event, the item and the column of a cell and the action.
    pub fn new<T: ?Sized>(
        routed_event: Option<&RoutedEvent<T>>,
        item: Option<BoxedValue>,
        column: Ref<TableViewColumn>,
        edit_action: TableViewEditAction,
    ) -> Self {
        let base = RoutedEventArgs::new();
        base.set_routed_event(routed_event);
        Self { base, item, column, edit_action, cancel: Cell::new(false) }
    }

    /// The item of the row of the cell.
    pub fn item(&self) -> &Option<BoxedValue> {
        &self.item
    }

    /// The column of the cell.
    pub fn column(&self) -> &Ref<TableViewColumn> {
        &self.column
    }

    /// How the edit is closed.
    pub fn edit_action(&self) -> TableViewEditAction {
        self.edit_action
    }

    /// Gets or sets whether the editor stays open.
    pub fn cancel(&self) -> bool {
        self.cancel.get()
    }

    pub fn set_cancel(&self, value: bool) {
        self.cancel.set(value);
    }
}
