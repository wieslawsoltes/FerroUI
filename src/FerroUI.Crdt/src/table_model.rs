//! CRDT-backed flat tabular models wired directly into FerroUI's [`TableView`] and
//! [`TableViewSource`] (ProDataGrid-style flat grid editing, sorting, filtering, grouping,
//! incremental row diffing, in-place cell notifications, and stable-ID peer cell presence).

use crate::doc::{ChangeSet, TableDelta};
use crate::error::Result;
use crate::presence::{PeerCursor, PeerIdentity, PeerSelection, PeerStatus};
use crate::session::{ListenerToken, MultiplayerSession};
use crate::types::ItemId;
use crate::value::{CrdtValue, IntoCrdtValue};
use ferroui_base::collections::{FerroList, NotifyCollectionChangedAction};
use ferroui_base::data::core::{Value, ValueType, INDEXER_NAME};
use ferroui_base::data::model::{Event, IBindableIndexer, INotifyPropertyChanged, ModelTypes};
use ferroui_base::data::BindingError;
use ferroui_base::interactivity::{Interactive, RoutedEventHandlerToken, RoutingStrategies};
use ferroui_base::{BoxedValue, Ref};
use ferroui_controls::primitives::SelectingItemsControl;
use ferroui_controls::selection::IReadOnlySelectionList;
use ferroui_controls::{
    IItemsList, IKeyIndexMapping, ItemsChangedEventArgs, ItemsChangedHandler, ItemsSource,
    ItemsView, SelectionChangedEventArgs, TableView, TableViewBeginningEditEventArgs,
    TableViewCellEditEndingEventArgs, TableViewColumn, TableViewSource,
};
use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

/// Converts a [`CrdtValue`] to an untyped FerroUI [`BoxedValue`] for data bindings.
pub(crate) fn crdt_to_boxed(value: &CrdtValue) -> Option<BoxedValue> {
    match value {
        CrdtValue::Null => None,
        CrdtValue::Bool(b) => Some(Rc::new(*b)),
        CrdtValue::Int(i) => Some(Rc::new(*i)),
        CrdtValue::Float(f) => Some(Rc::new(*f)),
        CrdtValue::String(s) => Some(Rc::new(s.clone())),
        CrdtValue::Bytes(b) => Some(Rc::new(b.clone())),
        other => Some(Rc::new(other.to_display_string())),
    }
}

/// Converts an untyped FerroUI [`BoxedValue`] from two-way bindings into a [`CrdtValue`].
pub(crate) fn boxed_to_crdt(value: Option<&BoxedValue>) -> CrdtValue {
    let Some(v) = value else {
        return CrdtValue::Null;
    };
    if let Some(s) = v.downcast_ref::<String>() {
        return CrdtValue::String(s.clone());
    }
    if let Some(&b) = v.downcast_ref::<bool>() {
        return CrdtValue::Bool(b);
    }
    if let Some(&i) = v.downcast_ref::<i64>() {
        return CrdtValue::Int(i);
    }
    if let Some(&i) = v.downcast_ref::<i32>() {
        return CrdtValue::Int(i64::from(i));
    }
    if let Some(&f) = v.downcast_ref::<f64>() {
        return CrdtValue::Float(f);
    }
    if let Some(&f) = v.downcast_ref::<f32>() {
        return CrdtValue::Float(f64::from(f));
    }
    if let Some(c) = v.downcast_ref::<CrdtValue>() {
        return c.clone();
    }
    CrdtValue::Null
}

/// Registers [`CrdtTableRow`] in FerroUI's per-thread [`ModelTypes`] registry so
/// `ReflectionBinding` (`[ColumnName]`) and `INotifyPropertyChanged` work out of the box on
/// `TableView`.
pub fn register_table_row_model_type() {
    if !ModelTypes::is_registered(TypeId::of::<CrdtTableRow>()) {
        ModelTypes::register::<CrdtTableRow>(|b| {
            b.notify_property_changed()
                .indexer()
                .read_only::<Value<String>>("RowId", |r| r.id.as_str().to_owned())
        });
    }
}

/// A single replicated row inside a [`CrdtTableModel`].
///
/// Implements [`INotifyPropertyChanged`] and [`IBindableIndexer`] (`row["Column"]`) so
/// `TableView` cells update in-place on local or remote CRDT cell edits without rebuilding rows.
pub struct CrdtTableRow {
    id: ItemId,
    table: Rc<String>,
    session: MultiplayerSession,
    cells: RefCell<BTreeMap<String, CrdtValue>>,
    property_changed: Event<str>,
}

impl PartialEq for CrdtTableRow {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.table == other.table
    }
}

impl std::fmt::Debug for CrdtTableRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CrdtTableRow")
            .field("id", &self.id)
            .field("table", &self.table)
            .field("cells", &*self.cells.borrow())
            .finish()
    }
}

impl INotifyPropertyChanged for CrdtTableRow {
    fn property_changed(&self) -> &Event<str> {
        &self.property_changed
    }
}

impl IBindableIndexer for CrdtTableRow {
    fn index_parameter_types(&self) -> Vec<ValueType> {
        vec![ValueType::of::<String>()]
    }

    fn value_type(&self) -> ValueType {
        ValueType::of::<BoxedValue>()
    }

    fn get(
        &self,
        arguments: &[BoxedValue],
    ) -> std::result::Result<Option<BoxedValue>, BindingError> {
        let col = arguments
            .first()
            .and_then(|v| v.downcast_ref::<String>())
            .ok_or_else(|| {
                BindingError::message("CrdtTableRow indexer expects a String column key")
            })?;
        Ok(self.cells.borrow().get(col).and_then(crdt_to_boxed))
    }

    fn set(
        &self,
        arguments: &[BoxedValue],
        value: Option<&BoxedValue>,
    ) -> std::result::Result<bool, BindingError> {
        let col = arguments
            .first()
            .and_then(|v| v.downcast_ref::<String>())
            .ok_or_else(|| {
                BindingError::message("CrdtTableRow indexer expects a String column key")
            })?;
        let crdt_val = boxed_to_crdt(value);
        self.set_cell(col.as_str(), crdt_val)
            .map_err(|e| BindingError::message(e.to_string()))?;
        Ok(true)
    }
}

impl CrdtTableRow {
    fn new(
        id: ItemId,
        table: Rc<String>,
        session: MultiplayerSession,
        initial: BTreeMap<String, CrdtValue>,
    ) -> Rc<Self> {
        register_table_row_model_type();
        Rc::new(Self {
            id,
            table,
            session,
            cells: RefCell::new(initial),
            property_changed: Event::new(),
        })
    }

    /// Stable cross-replica row identifier.
    #[inline]
    pub fn id(&self) -> &ItemId {
        &self.id
    }

    /// Reads a raw cell [`CrdtValue`].
    pub fn get(&self, column: &str) -> Option<CrdtValue> {
        self.cells.borrow().get(column).cloned()
    }

    /// Reads a cell formatted as a string (empty string if missing/null).
    pub fn get_str(&self, column: &str) -> String {
        self.cells
            .borrow()
            .get(column)
            .map(CrdtValue::to_display_string)
            .unwrap_or_default()
    }

    /// Reads a boolean cell (defaults to `false`).
    pub fn get_bool(&self, column: &str) -> bool {
        self.cells
            .borrow()
            .get(column)
            .and_then(CrdtValue::as_bool)
            .unwrap_or(false)
    }

    /// Reads an `i64` cell (defaults to `0`).
    pub fn get_i64(&self, column: &str) -> i64 {
        self.cells
            .borrow()
            .get(column)
            .and_then(CrdtValue::as_i64)
            .unwrap_or(0)
    }

    /// Reads an `f64` cell (defaults to `0.0`).
    pub fn get_f64(&self, column: &str) -> f64 {
        self.cells
            .borrow()
            .get(column)
            .and_then(CrdtValue::as_f64)
            .unwrap_or(0.0)
    }

    /// Returns a cloned snapshot of all live cells in this row.
    pub fn cells_snapshot(&self) -> BTreeMap<String, CrdtValue> {
        self.cells.borrow().clone()
    }

    /// Writes a cell directly into the backing CRDT table (creating an undoable replicated op).
    pub fn set_cell(&self, column: impl Into<String>, value: impl IntoCrdtValue) -> Result<()> {
        let column = column.into();
        self.session.table_set_cell(
            self.table.as_str(),
            self.id.clone(),
            column,
            value.into_crdt_value(),
        )?;
        Ok(())
    }

    fn apply_doc_cells(&self, updated: BTreeMap<String, CrdtValue>, dirty_cols: &BTreeSet<String>) {
        *self.cells.borrow_mut() = updated;
        if dirty_cols.is_empty() {
            return;
        }
        for col in dirty_cols {
            self.property_changed.raise(col.as_str());
        }
        self.property_changed.raise(INDEXER_NAME);
    }
}

/// Active remote peer cell focus resolved to its live row index in a [`CrdtTableModel`] or
/// filtered/sorted [`TableViewSource`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedTablePeerCursor {
    pub identity: PeerIdentity,
    pub row_id: ItemId,
    pub column_id: String,
    /// Current visual row index in the model (or view source).
    pub row_index: usize,
    pub editing: bool,
}

/// `IItemsList` + `IKeyIndexMapping` adapter exposing [`CrdtTableModel`]'s live rows to `TableView`.
struct CrdtTableItemsList {
    rows: FerroList<Rc<CrdtTableRow>>,
    handlers: RefCell<Vec<(u64, Rc<ItemsChangedHandler>)>>,
    next_token: Cell<u64>,
    list_token: Cell<Option<u64>>,
}

impl CrdtTableItemsList {
    fn new(rows: FerroList<Rc<CrdtTableRow>>) -> Rc<Self> {
        let this = Rc::new_cyclic(|weak: &Weak<Self>| {
            let weak_cb = weak.clone();
            let token = rows.add_collection_changed(Rc::new(move |e| {
                if let Some(this) = weak_cb.upgrade() {
                    let new_items: Vec<Option<BoxedValue>> = e
                        .new_items
                        .iter()
                        .map(|r| Some(r.clone() as BoxedValue))
                        .collect();
                    let old_items: Vec<Option<BoxedValue>> = e
                        .old_items
                        .iter()
                        .map(|r| Some(r.clone() as BoxedValue))
                        .collect();
                    let args = ItemsChangedEventArgs {
                        action: e.action,
                        new_items: ItemsView::from_slice(&new_items),
                        old_items: ItemsView::from_slice(&old_items),
                        new_starting_index: e.new_starting_index,
                        old_starting_index: e.old_starting_index,
                    };
                    let snapshot: Vec<Rc<ItemsChangedHandler>> = this
                        .handlers
                        .borrow()
                        .iter()
                        .map(|(_, h)| h.clone())
                        .collect();
                    for handler in snapshot {
                        handler(&args);
                    }
                }
            }));
            Self {
                rows: rows.clone(),
                handlers: RefCell::new(Vec::new()),
                next_token: Cell::new(1),
                list_token: Cell::new(Some(token)),
            }
        });
        this
    }
}

impl Drop for CrdtTableItemsList {
    fn drop(&mut self) {
        if let Some(token) = self.list_token.take() {
            self.rows.remove_collection_changed(token);
        }
    }
}

impl IKeyIndexMapping for CrdtTableItemsList {
    fn key_from_index(&self, index: i32) -> String {
        if index < 0 {
            return String::new();
        }
        let idx = index as usize;
        if idx < self.rows.count() {
            self.rows.get(idx).id().as_str().to_owned()
        } else {
            String::new()
        }
    }

    fn index_from_key(&self, key: &str) -> i32 {
        for i in 0..self.rows.count() {
            if self.rows.get(i).id().as_str() == key {
                return i as i32;
            }
        }
        -1
    }
}

impl IItemsList for CrdtTableItemsList {
    fn key_index_mapping(&self) -> Option<&dyn IKeyIndexMapping> {
        Some(self)
    }

    fn count(&self) -> usize {
        self.rows.count()
    }

    fn get_at(&self, index: usize) -> Option<BoxedValue> {
        Some(self.rows.get(index) as BoxedValue)
    }

    fn index_of(&self, item: &Option<BoxedValue>) -> i32 {
        let Some(boxed) = item else {
            return -1;
        };
        let Some(target) = boxed.downcast_ref::<CrdtTableRow>() else {
            return -1;
        };
        for i in 0..self.rows.count() {
            if self.rows.get(i).id() == target.id() {
                return i as i32;
            }
        }
        -1
    }

    fn is_notifying(&self) -> bool {
        true
    }

    fn add_collection_changed(&self, handler: Rc<ItemsChangedHandler>) -> Option<u64> {
        let token = self.next_token.get();
        self.next_token.set(token + 1);
        self.handlers.borrow_mut().push((token, handler));
        Some(token)
    }

    fn remove_collection_changed(&self, token: u64) {
        self.handlers.borrow_mut().retain(|(t, _)| *t != token);
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

struct TableModelInner {
    session: MultiplayerSession,
    table_name: Rc<String>,
    rows: FerroList<Rc<CrdtTableRow>>,
    by_id: RefCell<BTreeMap<ItemId, Rc<CrdtTableRow>>>,
    items_list: Rc<CrdtTableItemsList>,
    listener_token: Cell<Option<ListenerToken>>,
}

impl Drop for TableModelInner {
    fn drop(&mut self) {
        if let Some(token) = self.listener_token.take() {
            self.session.unsubscribe_changes(token);
        }
    }
}

/// First-class CRDT-backed flat tabular model for FerroUI [`TableView`] (ProDataGrid-style grids).
///
/// Automatically synchronizes local and remote CRDT row inserts, deletes, reorders, cell edits,
/// and undo/redo into incremental `FerroList` + `INotifyPropertyChanged` notifications while
/// exposing stable-ID multiplayer cell/row presence.
#[derive(Clone)]
pub struct CrdtTableModel {
    inner: Rc<TableModelInner>,
}

/// Convenient alias for developers targeting ProDataGrid-style flat tabular grids.
pub type CrdtDataGridModel = CrdtTableModel;

impl CrdtTableModel {
    /// Connects a collaborative flat table model to named CRDT table `table_name` inside `session`.
    pub fn new(session: MultiplayerSession, table_name: impl Into<String>) -> Self {
        register_table_row_model_type();
        let table_name = Rc::new(table_name.into());
        let rows = FerroList::<Rc<CrdtTableRow>>::new();
        let items_list = CrdtTableItemsList::new(rows.clone());

        let inner = Rc::new(TableModelInner {
            session: session.clone(),
            table_name: table_name.clone(),
            rows,
            by_id: RefCell::new(BTreeMap::new()),
            items_list,
            listener_token: Cell::new(None),
        });

        let model = Self { inner };
        model.reconcile_full();

        let weak = Rc::downgrade(&model.inner);
        let watched = table_name;
        let token = session.subscribe_changes(move |changes: &ChangeSet| {
            let Some(inner) = weak.upgrade() else {
                return;
            };
            if let Some(delta) = changes.tables.get(watched.as_str()) {
                let model = CrdtTableModel { inner };
                model.apply_delta(delta);
            }
        });
        model.inner.listener_token.set(Some(token));
        model
    }

    /// Returns the CRDT table name.
    pub fn table_name(&self) -> &str {
        self.inner.table_name.as_str()
    }

    /// Returns the underlying [`MultiplayerSession`].
    pub fn session(&self) -> &MultiplayerSession {
        &self.inner.session
    }

    /// Returns a notifying [`ItemsSource`] with stable-key `IKeyIndexMapping` ready for [`TableView`]'s `set_items_source`.
    pub fn items_source(&self) -> ItemsSource {
        ItemsSource::new(self.inner.items_list.clone())
    }

    /// Wraps this table in a [`TableViewSource`] supporting client-side filtering, sorting, and grouping.
    pub fn table_view_source(&self) -> Rc<TableViewSource> {
        TableViewSource::from(self.items_source())
    }

    /// Returns the live notifying [`FerroList`] of rows.
    pub fn rows_list(&self) -> FerroList<Rc<CrdtTableRow>> {
        self.inner.rows.clone()
    }

    /// Returns the number of live rows.
    pub fn row_count(&self) -> usize {
        self.inner.rows.count()
    }

    /// Returns the row at visual index `index`, if in bounds.
    pub fn row_at(&self, index: usize) -> Option<Rc<CrdtTableRow>> {
        if index < self.inner.rows.count() {
            Some(self.inner.rows.get(index))
        } else {
            None
        }
    }

    /// Looks up a live row by its stable [`ItemId`].
    pub fn row_by_id(&self, id: &ItemId) -> Option<Rc<CrdtTableRow>> {
        self.inner.by_id.borrow().get(id).cloned()
    }

    /// Returns the current visual index of `id` in the model.
    pub fn index_of_row(&self, id: &ItemId) -> Option<usize> {
        (0..self.inner.rows.count()).find(|&i| self.inner.rows.get(i).id() == id)
    }

    /// Appends a new row to the end of the table, returning its stable [`ItemId`].
    pub fn append_row(&self, cells: BTreeMap<String, CrdtValue>) -> Result<ItemId> {
        self.insert_row(self.row_count(), cells)
    }

    /// Inserts a new row at `index`, returning its stable [`ItemId`].
    pub fn insert_row(&self, index: usize, cells: BTreeMap<String, CrdtValue>) -> Result<ItemId> {
        self.inner
            .session
            .table_insert_row(self.inner.table_name.as_str(), index, cells)
    }

    /// Updates a single cell `(row_id, column) = value`.
    pub fn set_cell(
        &self,
        row_id: &ItemId,
        column: impl Into<String>,
        value: impl IntoCrdtValue,
    ) -> Result<()> {
        self.inner.session.table_set_cell(
            self.inner.table_name.as_str(),
            row_id.clone(),
            column,
            value.into_crdt_value(),
        )?;
        Ok(())
    }

    /// Reads a single cell value directly from the CRDT table.
    pub fn get_cell(&self, row_id: &ItemId, column: &str) -> Option<CrdtValue> {
        self.inner
            .by_id
            .borrow()
            .get(row_id)
            .and_then(|r| r.get(column))
    }

    /// Reorders `row_id` to `target_index` conflict-freely.
    pub fn move_row(&self, row_id: &ItemId, target_index: usize) -> Result<()> {
        self.inner.session.table_move_row(
            self.inner.table_name.as_str(),
            row_id.clone(),
            target_index,
        )?;
        Ok(())
    }

    /// Soft-deletes `row_id` (reversible via conflict-free undo).
    pub fn remove_row(&self, row_id: &ItemId) -> Result<()> {
        self.inner
            .session
            .table_remove_row(self.inner.table_name.as_str(), row_id.clone())?;
        Ok(())
    }

    /// Publishes the local peer's focused cell `(row_id, column_id)` into multiplayer presence.
    pub fn set_local_cell_cursor(
        &self,
        row_id: &ItemId,
        column_id: impl Into<String>,
        editing: bool,
    ) -> Result<()> {
        self.inner.session.set_cursor(Some(PeerCursor::GridCell {
            grid_id: self.inner.table_name.as_str().to_owned(),
            row_id: row_id.as_str().to_owned(),
            column_id: column_id.into(),
            editing,
        }))?;
        Ok(())
    }

    /// Publishes the local peer's selected stable row IDs into multiplayer presence.
    pub fn set_local_selected_rows(&self, row_ids: Vec<ItemId>) -> Result<()> {
        let selection = PeerSelection {
            items: row_ids
                .into_iter()
                .map(|id| id.as_str().to_owned())
                .collect(),
            ..Default::default()
        };
        self.inner.session.set_selection(selection)?;
        Ok(())
    }

    /// Resolves active remote peers' grid cell cursors to current row indexes in this model.
    pub fn peer_cell_cursors(&self) -> Vec<ResolvedTablePeerCursor> {
        let peers = self
            .inner
            .session
            .grid_peers(self.inner.table_name.as_str());
        let mut out = Vec::new();
        for peer in peers {
            if let Some(PeerCursor::GridCell {
                grid_id,
                row_id,
                column_id,
                editing,
            }) = peer.cursor
            {
                if grid_id == self.inner.table_name.as_str() {
                    let item_id = ItemId::from(row_id);
                    if let Some(row_index) = self.index_of_row(&item_id) {
                        out.push(ResolvedTablePeerCursor {
                            identity: peer.identity,
                            row_id: item_id,
                            column_id,
                            row_index,
                            editing,
                        });
                    }
                }
            }
        }
        out
    }

    /// Resolves active remote peers' grid cell cursors to their *filtered/sorted* row indexes
    /// inside a [`TableViewSource`].
    pub fn peer_cell_cursors_in_view(
        &self,
        view: &TableViewSource,
    ) -> Vec<ResolvedTablePeerCursor> {
        let peers = self
            .inner
            .session
            .grid_peers(self.inner.table_name.as_str());
        let mut out = Vec::new();
        let view_count = view.count();
        for peer in peers {
            if let Some(PeerCursor::GridCell {
                grid_id,
                row_id,
                column_id,
                editing,
            }) = peer.cursor
            {
                if grid_id == self.inner.table_name.as_str() {
                    let item_id = ItemId::from(row_id);
                    for vi in 0..view_count {
                        if let Some(boxed) = view.get_at(vi) {
                            if boxed
                                .downcast_ref::<CrdtTableRow>()
                                .is_some_and(|r| r.id() == &item_id)
                            {
                                out.push(ResolvedTablePeerCursor {
                                    identity: peer.identity.clone(),
                                    row_id: item_id.clone(),
                                    column_id: column_id.clone(),
                                    row_index: vi,
                                    editing,
                                });
                                break;
                            }
                        }
                    }
                }
            }
        }
        out
    }

    /// Attaches multiplayer row-selection and in-place cell-editing presence listeners to `table`
    /// without replacing its existing `ItemsSource`.
    ///
    /// Returns a [`TableSelectionPresenceGuard`] that detaches all handlers on drop.
    pub fn attach_table_view_presence(
        &self,
        table: &Ref<TableView>,
    ) -> TableSelectionPresenceGuard {
        let model_sel = self.clone();
        let weak_tbl_sel = table.downgrade();
        let sel_token = table.add_handler_with(
            SelectingItemsControl::selection_changed_event(),
            move |_: &Interactive, _: &SelectionChangedEventArgs| {
                let Some(tbl) = weak_tbl_sel.upgrade() else {
                    return;
                };
                let selected_items = tbl.selection().selected_items();
                let count = IReadOnlySelectionList::count(&*selected_items);
                let mut stable_ids = Vec::with_capacity(count);
                for i in 0..count {
                    if let Some(boxed) = IReadOnlySelectionList::get(&*selected_items, i) {
                        if let Some(row) = boxed.downcast_ref::<CrdtTableRow>() {
                            stable_ids.push(row.id().clone());
                        }
                    }
                }
                let _ = model_sel.set_local_selected_rows(stable_ids);
            },
            RoutingStrategies::DIRECT | RoutingStrategies::BUBBLE,
            true,
        );

        let model_begin = self.clone();
        let weak_tbl_begin = table.downgrade();
        let begin_edit_token = table.add_handler_with(
            TableView::beginning_edit_event(),
            move |_: &Interactive, args: &TableViewBeginningEditEventArgs| {
                if args.cancel() {
                    return;
                }
                let Some(tbl) = weak_tbl_begin.upgrade() else {
                    return;
                };
                if let Some(row) = args
                    .item()
                    .as_ref()
                    .and_then(|b| b.downcast_ref::<CrdtTableRow>())
                {
                    let col_id = resolve_table_column_id(&tbl, args.column());
                    let _ = model_begin.set_local_cell_cursor(row.id(), col_id.clone(), true);
                    let _ = model_begin
                        .session()
                        .set_status(PeerStatus::Editing(format!(
                            "{}.{col_id}",
                            model_begin.table_name()
                        )));
                }
            },
            RoutingStrategies::DIRECT | RoutingStrategies::BUBBLE,
            true,
        );

        let model_end = self.clone();
        let weak_tbl_end = table.downgrade();
        let end_edit_token = table.add_handler_with(
            TableView::cell_edit_ending_event(),
            move |_: &Interactive, args: &TableViewCellEditEndingEventArgs| {
                if args.cancel() {
                    return;
                }
                let Some(tbl) = weak_tbl_end.upgrade() else {
                    return;
                };
                if let Some(row) = args
                    .item()
                    .as_ref()
                    .and_then(|b| b.downcast_ref::<CrdtTableRow>())
                {
                    let col_id = resolve_table_column_id(&tbl, args.column());
                    let _ = model_end.set_local_cell_cursor(row.id(), col_id, false);
                    let _ = model_end.session().set_status(PeerStatus::Active);
                }
            },
            RoutingStrategies::DIRECT | RoutingStrategies::BUBBLE,
            true,
        );

        TableSelectionPresenceGuard {
            table: Some(table.clone()),
            sel_token: Some(sel_token),
            begin_edit_token: Some(begin_edit_token),
            end_edit_token: Some(end_edit_token),
        }
    }

    /// Wires this model directly to a FerroUI [`TableView`], setting its `ItemsSource` and
    /// automatically publishing local row selections and in-place cell edits into multiplayer presence.
    ///
    /// Hold the returned [`TableSelectionPresenceGuard`] for as long as presence publishing should
    /// stay active.
    pub fn bind_table_view(&self, table: &Ref<TableView>) -> TableSelectionPresenceGuard {
        table.set_items_source(Some(self.items_source()));
        self.attach_table_view_presence(table)
    }

    /// Wires a filtered/sorted [`TableViewSource`] created from this model to `table` and publishes
    /// local row selections and in-place cell edits into multiplayer presence automatically.
    pub fn bind_table_view_source(
        &self,
        table: &Ref<TableView>,
        source: &Rc<TableViewSource>,
    ) -> TableSelectionPresenceGuard {
        table.set_items_source(Some(ItemsSource::new(source.clone())));
        self.attach_table_view_presence(table)
    }

    fn apply_delta(&self, delta: &TableDelta) {
        if delta.structure_changed {
            self.reconcile_full();
        }
        if !delta.modified_cells.is_empty() {
            let table_name = self.inner.table_name.clone();
            let updates = self.inner.session.with_doc(|doc| {
                let Some(tbl) = doc.table(table_name.as_str()) else {
                    return Vec::new();
                };
                let by_id = self.inner.by_id.borrow();
                delta
                    .modified_cells
                    .iter()
                    .filter_map(|(row_id, cols)| {
                        by_id
                            .get(row_id)
                            .map(|row| (row.clone(), tbl.row_cells(row_id), cols.clone()))
                    })
                    .collect()
            });
            for (row, cells, cols) in updates {
                row.apply_doc_cells(cells, &cols);
            }
        }
    }

    fn reconcile_full(&self) {
        let table_name = self.inner.table_name.clone();
        let target: Vec<(ItemId, BTreeMap<String, CrdtValue>)> =
            self.inner.session.with_doc(|doc| {
                let Some(tbl) = doc.table(table_name.as_str()) else {
                    return Vec::new();
                };
                tbl.live_row_ids()
                    .into_iter()
                    .map(|id| {
                        let cells = tbl.row_cells(&id);
                        (id, cells)
                    })
                    .collect()
            });

        reconcile_ferro_list_rows(
            &self.inner.rows,
            &self.inner.by_id,
            target,
            |id, cells| {
                CrdtTableRow::new(
                    id,
                    self.inner.table_name.clone(),
                    self.inner.session.clone(),
                    cells,
                )
            },
            |row, cells| {
                let dirty: BTreeSet<String> = {
                    let existing = row.cells.borrow();
                    let mut diff = BTreeSet::new();
                    for (k, v) in &cells {
                        if existing.get(k) != Some(v) {
                            diff.insert(k.clone());
                        }
                    }
                    for k in existing.keys() {
                        if !cells.contains_key(k) {
                            diff.insert(k.clone());
                        }
                    }
                    diff
                };
                if !dirty.is_empty() {
                    row.apply_doc_cells(cells, &dirty);
                }
            },
        );
    }
}

/// RAII subscription guard returned by [`CrdtTableModel::bind_table_view`] and
/// [`CrdtTableModel::attach_table_view_presence`]; detaches `TableView` selection and editing
/// presence listeners on drop.
pub struct TableSelectionPresenceGuard {
    table: Option<Ref<TableView>>,
    sel_token: Option<RoutedEventHandlerToken>,
    begin_edit_token: Option<RoutedEventHandlerToken>,
    end_edit_token: Option<RoutedEventHandlerToken>,
}

impl Drop for TableSelectionPresenceGuard {
    fn drop(&mut self) {
        if let Some(table) = self.table.take() {
            if let Some(t) = self.sel_token.take() {
                table.remove_handler(SelectingItemsControl::selection_changed_event(), t);
            }
            if let Some(t) = self.begin_edit_token.take() {
                table.remove_handler(TableView::beginning_edit_event(), t);
            }
            if let Some(t) = self.end_edit_token.take() {
                table.remove_handler(TableView::cell_edit_ending_event(), t);
            }
        }
    }
}

fn resolve_table_column_id(table: &Ref<TableView>, column: &Ref<TableViewColumn>) -> String {
    if let Some(path) = column.sort_member_path().filter(|s| !s.is_empty()) {
        return path;
    }
    if let Some(header) = column
        .header()
        .and_then(|h| h.downcast_ref::<String>().cloned())
        .filter(|s| !s.is_empty())
    {
        return header;
    }
    let cols = table.columns();
    for i in 0..cols.count() {
        if cols.get(i) == *column {
            return format!("col_{i}");
        }
    }
    "cell".to_owned()
}

/// Incrementally reconciles a `FerroList<Rc<Row>>` against an ordered list of `(ItemId, Data)`,
/// emitting minimal `Remove`, `Insert`, and `Move` collection notifications without resetting
/// unaffected rows or holding `by_id` borrowed across callbacks.
pub(crate) fn reconcile_ferro_list_rows<Row, Id, Data>(
    list: &FerroList<Rc<Row>>,
    by_id: &RefCell<BTreeMap<Id, Rc<Row>>>,
    target: Vec<(Id, Data)>,
    mut make_row: impl FnMut(Id, Data) -> Rc<Row>,
    mut update_row: impl FnMut(&Rc<Row>, Data),
) where
    Row: PartialEq + 'static,
    Id: Ord + Clone,
{
    let target_ids: BTreeSet<Id> = target.iter().map(|(id, _)| id.clone()).collect();

    // 1. Prune removed rows from `by_id` BEFORE raising FerroList notifications so re-entrant
    //    listeners querying `row_by_id(...)` never panic or see deleted entries.
    let to_remove_indices = {
        let mut map = by_id.borrow_mut();
        let mut indices = Vec::new();
        let mut removed_ids = Vec::new();
        for i in 0..list.count() {
            let row = list.get(i);
            if let Some((id, _)) = map.iter().find(|(_, r)| Rc::ptr_eq(r, &row)) {
                if !target_ids.contains(id) {
                    indices.push(i);
                    removed_ids.push(id.clone());
                }
            }
        }
        for id in removed_ids {
            map.remove(&id);
        }
        indices
    };
    for idx in to_remove_indices.into_iter().rev() {
        list.remove_at(idx);
    }

    // 2. Insert new rows and reorder existing rows into exact target order.
    for (target_idx, (id, data)) in target.into_iter().enumerate() {
        let existing = by_id.borrow().get(&id).cloned();
        if let Some(existing) = existing {
            update_row(&existing, data);
            let current_pos = (0..list.count()).find(|&i| Rc::ptr_eq(&list.get(i), &existing));
            if let Some(cur) = current_pos {
                if cur != target_idx {
                    list.move_item(cur, target_idx);
                }
            } else {
                list.insert(target_idx, existing);
            }
        } else {
            let row = make_row(id.clone(), data);
            by_id.borrow_mut().insert(id, row.clone());
            list.insert(target_idx, row);
        }
    }

    // Touch NotifyCollectionChangedAction to guarantee compiler knows incremental notifications were used.
    let _ = NotifyCollectionChangedAction::Move;
}
