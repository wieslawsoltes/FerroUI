//! First-class CRDT models wired directly into `ferroui-treedatagrid-core`:
//! - [`CrdtFlatGridModel`] / [`CrdtGridRow`] -> [`FlatTreeDataGridSource`] (with conflict-free
//!   row inserts, moves/drag-and-drop, per-cell editing, and undo/redo)
//! - [`CrdtHierarchicalGridModel`] / [`CrdtTreeRow`] -> [`HierarchicalTreeDataGridSource`]
//!   (powered by Kleppmann's cycle-free [`crate::MoveTree`] CRDT!)
//! - Stable-ID selection and cell cursor presence bridges for [`TreeDataGridRowSelectionModel`]
//!   and [`TreeDataGridCellSelectionModel`] (`IndexPath` & `CellIndex`).

use crate::doc::{ChangeSet, TableDelta, TreeDelta};
use crate::error::Result;
use crate::presence::{GridSelectionRange, PeerCursor, PeerIdentity, PeerSelection};
use crate::session::{ListenerToken, MultiplayerSession};
use crate::types::{ItemId, NodeId, TreeParent};
use crate::value::{CrdtValue, IntoCrdtValue};
use ferroui_base::collections::{FerroList, NotifyCollectionChangedEventArgs};
use ferroui_base::data::core::{Value, ValueType, INDEXER_NAME};
use ferroui_base::data::model::{Event, IBindableIndexer, INotifyPropertyChanged, ModelTypes};
use ferroui_base::data::BindingError;
use ferroui_base::BoxedValue;
use ferroui_treedatagrid_core::model_collection::{
    ModelCollection, Models, ModelsChangedHandler, MutableModelCollection,
};
use ferroui_treedatagrid_core::models::{
    CheckBoxColumn, ColumnOptions, ColumnRef, HierarchicalExpanderColumn, IRows, TextColumn,
};
use ferroui_treedatagrid_core::selection::{
    TreeDataGridCellSelectionModel, TreeDataGridRowSelectionModel,
};
use ferroui_treedatagrid_core::{
    Accessor, CellIndex, FlatTreeDataGridSource, GridLength, HierarchicalTreeDataGridSource,
    IndexPath,
};
use std::any::TypeId;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

fn crdt_to_boxed_val(value: &CrdtValue) -> Option<BoxedValue> {
    match value {
        CrdtValue::Null => None,
        CrdtValue::Bool(b) => Some(Rc::new(*b)),
        CrdtValue::Int(i) => Some(Rc::new(*i)),
        CrdtValue::Float(f) => Some(Rc::new(*f)),
        CrdtValue::String(s) => Some(Rc::new(s.clone())),
        other => Some(Rc::new(other.to_display_string())),
    }
}

fn boxed_to_crdt_val(value: Option<&BoxedValue>) -> CrdtValue {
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
    if let Some(c) = v.downcast_ref::<CrdtValue>() {
        return c.clone();
    }
    CrdtValue::Null
}

/// Registers [`CrdtGridRow`] and [`CrdtTreeRow`] with FerroUI's per-thread [`ModelTypes`]
/// registry so TreeDataGrid property observers (`INotifyPropertyChanged`) automatically refresh
/// edited cells.
pub fn register_treedatagrid_model_types() {
    if !ModelTypes::is_registered(TypeId::of::<CrdtGridRow>()) {
        ModelTypes::register::<CrdtGridRow>(|b| {
            b.notify_property_changed()
                .indexer()
                .read_only::<Value<String>>("RowId", |r| r.id.as_str().to_owned())
        });
    }
    if !ModelTypes::is_registered(TypeId::of::<CrdtTreeRow>()) {
        ModelTypes::register::<CrdtTreeRow>(|b| {
            b.notify_property_changed()
                .indexer()
                .read_only::<Value<String>>("NodeId", |r| r.id.as_str().to_owned())
                .read_only::<Value<bool>>("HasChildren", |r| r.has_children())
        });
    }
}

/// Resolved remote peer cell presence inside a [`FlatTreeDataGridSource`] or
/// [`HierarchicalTreeDataGridSource`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedTreeDataGridPeerCell {
    pub identity: PeerIdentity,
    pub stable_row_id: String,
    pub column_id: String,
    pub cell_index: CellIndex,
    pub editing: bool,
}

/// RAII subscription guard returned by selection-presence bindings; unsubscribes on drop.
pub struct GridSelectionPresenceGuard {
    cleanup: Option<Box<dyn FnOnce()>>,
}

impl Drop for GridSelectionPresenceGuard {
    fn drop(&mut self) {
        if let Some(cleanup) = self.cleanup.take() {
            cleanup();
        }
    }
}

// ================================================================================================
// Flat TreeDataGrid CRDT Model
// ================================================================================================

/// A single replicated flat row for [`FlatTreeDataGridSource<CrdtGridRow>`].
pub struct CrdtGridRow {
    id: ItemId,
    table: Rc<String>,
    session: MultiplayerSession,
    cells: RefCell<BTreeMap<String, CrdtValue>>,
    property_changed: Event<str>,
}

impl PartialEq for CrdtGridRow {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.table == other.table
    }
}

impl std::fmt::Debug for CrdtGridRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CrdtGridRow")
            .field("id", &self.id)
            .field("cells", &*self.cells.borrow())
            .finish()
    }
}

impl INotifyPropertyChanged for CrdtGridRow {
    fn property_changed(&self) -> &Event<str> {
        &self.property_changed
    }
}

impl IBindableIndexer for CrdtGridRow {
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
            .ok_or_else(|| BindingError::message("CrdtGridRow indexer expects a String key"))?;
        Ok(self.cells.borrow().get(col).and_then(crdt_to_boxed_val))
    }
    fn set(
        &self,
        arguments: &[BoxedValue],
        value: Option<&BoxedValue>,
    ) -> std::result::Result<bool, BindingError> {
        let col = arguments
            .first()
            .and_then(|v| v.downcast_ref::<String>())
            .ok_or_else(|| BindingError::message("CrdtGridRow indexer expects a String key"))?;
        self.set_cell(col.as_str(), boxed_to_crdt_val(value))
            .map_err(|e| BindingError::message(e.to_string()))?;
        Ok(true)
    }
}

impl CrdtGridRow {
    fn new(
        id: ItemId,
        table: Rc<String>,
        session: MultiplayerSession,
        cells: BTreeMap<String, CrdtValue>,
    ) -> Rc<Self> {
        register_treedatagrid_model_types();
        Rc::new(Self {
            id,
            table,
            session,
            cells: RefCell::new(cells),
            property_changed: Event::new(),
        })
    }

    /// Returns this row's stable CRDT [`ItemId`].
    #[inline]
    pub fn id(&self) -> &ItemId {
        &self.id
    }

    /// Reads a raw cell value.
    pub fn get(&self, column: &str) -> Option<CrdtValue> {
        self.cells.borrow().get(column).cloned()
    }

    /// Reads a cell formatted as a string.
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

    /// Writes a cell directly into the CRDT table (undoable & broadcast).
    pub fn set_cell(&self, column: impl Into<String>, value: impl IntoCrdtValue) -> Result<()> {
        self.session.table_set_cell(
            self.table.as_str(),
            self.id.clone(),
            column,
            value.into_crdt_value(),
        )?;
        Ok(())
    }

    fn apply_doc_cells(&self, updated: BTreeMap<String, CrdtValue>, dirty: &BTreeSet<String>) {
        *self.cells.borrow_mut() = updated;
        if dirty.is_empty() {
            return;
        }
        for col in dirty {
            self.property_changed.raise(col.as_str());
        }
        self.property_changed.raise(INDEXER_NAME);
    }
}

/// `ModelCollection` + `MutableModelCollection` adapter backing [`CrdtFlatGridModel`],
/// forwarding drag-and-drop row moves directly to CRDT operations.
struct CrdtFlatRowCollection {
    session: MultiplayerSession,
    table_name: Rc<String>,
    list: FerroList<Rc<CrdtGridRow>>,
}

impl ModelCollection<CrdtGridRow> for CrdtFlatRowCollection {
    fn count(&self) -> usize {
        self.list.count()
    }

    fn get(&self, index: usize) -> Rc<CrdtGridRow> {
        self.list.get(index)
    }

    fn index_of(&self, model: &Rc<CrdtGridRow>) -> Option<usize> {
        (0..self.list.count()).find(|&i| self.list.get(i).id() == model.id())
    }

    fn add_collection_changed(
        &self,
        handler: Rc<ModelsChangedHandler<CrdtGridRow>>,
    ) -> Option<u64> {
        Some(self.list.add_collection_changed(handler))
    }

    fn remove_collection_changed(&self, token: u64) {
        self.list.remove_collection_changed(token);
    }

    fn is_notifying(&self) -> bool {
        true
    }

    fn as_mutable(&self) -> Option<&dyn MutableModelCollection<CrdtGridRow>> {
        Some(self)
    }

    fn to_vec(&self) -> Vec<Rc<CrdtGridRow>> {
        self.list.to_vec()
    }
}

impl MutableModelCollection<CrdtGridRow> for CrdtFlatRowCollection {
    fn insert(&self, index: usize, model: Rc<CrdtGridRow>) {
        // If this model already exists in the CRDT table (e.g. TreeDataGrid drag-and-drop move),
        // atomically move and resurrect it to `index` in a single CRDT op / undo step;
        // otherwise insert its cells as a new CRDT row.
        let existing_key = self.session.with_doc(|doc| {
            doc.table(self.table_name.as_str()).and_then(|t| {
                t.rows
                    .entry(model.id())
                    .map(|_| t.rows.key_for_move_to(model.id(), index))
            })
        });
        if let Some(order_key) = existing_key {
            let _ = self.session.commit_local(
                format!("Move row in {}", self.table_name),
                vec![
                    crate::doc::CrdtEdit::TableMoveRow {
                        table: self.table_name.as_str().to_owned(),
                        row_id: model.id().clone(),
                        order_key,
                    },
                    crate::doc::CrdtEdit::TableSetRowAlive {
                        table: self.table_name.as_str().to_owned(),
                        row_id: model.id().clone(),
                        alive: true,
                    },
                ],
                None,
            );
        } else {
            let cells = model.cells.borrow().clone();
            let _ = self
                .session
                .table_insert_row(self.table_name.as_str(), index, cells);
        }
    }

    fn remove_at(&self, index: usize) {
        if index < self.list.count() {
            let id = self.list.get(index).id().clone();
            let _ = self.session.table_remove_row(self.table_name.as_str(), id);
        }
    }

    fn set(&self, index: usize, model: Rc<CrdtGridRow>) {
        if index < self.list.count() {
            let target_id = self.list.get(index).id().clone();
            let cells = model.cells.borrow().clone();
            if cells.is_empty() {
                return;
            }
            let edits: Vec<crate::doc::CrdtEdit> = cells
                .into_iter()
                .map(|(column, value)| crate::doc::CrdtEdit::TableSetCell {
                    table: self.table_name.as_str().to_owned(),
                    row_id: target_id.clone(),
                    column,
                    value,
                })
                .collect();
            let _ = self.session.commit_local(
                format!("Update row in {}", self.table_name),
                edits,
                None,
            );
        }
    }
}

struct FlatGridInner {
    session: MultiplayerSession,
    table_name: Rc<String>,
    rows: FerroList<Rc<CrdtGridRow>>,
    collection: Rc<CrdtFlatRowCollection>,
    by_id: RefCell<BTreeMap<ItemId, Rc<CrdtGridRow>>>,
    listener_token: Cell<Option<ListenerToken>>,
}

impl Drop for FlatGridInner {
    fn drop(&mut self) {
        if let Some(token) = self.listener_token.take() {
            self.session.unsubscribe_changes(token);
        }
    }
}

/// First-class CRDT-backed flat model for [`FlatTreeDataGridSource<CrdtGridRow>`].
#[derive(Clone)]
pub struct CrdtFlatGridModel {
    inner: Rc<FlatGridInner>,
}

impl CrdtFlatGridModel {
    /// Connects a collaborative flat TreeDataGrid model to `table_name` inside `session`.
    pub fn new(session: MultiplayerSession, table_name: impl Into<String>) -> Self {
        register_treedatagrid_model_types();
        let table_name = Rc::new(table_name.into());
        let rows = FerroList::<Rc<CrdtGridRow>>::new();
        let collection = Rc::new(CrdtFlatRowCollection {
            session: session.clone(),
            table_name: table_name.clone(),
            list: rows.clone(),
        });
        let inner = Rc::new(FlatGridInner {
            session: session.clone(),
            table_name: table_name.clone(),
            rows,
            collection,
            by_id: RefCell::new(BTreeMap::new()),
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
                let model = CrdtFlatGridModel { inner };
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

    /// Returns the notifying `Models<CrdtGridRow>` collection for [`FlatTreeDataGridSource::new`].
    pub fn models(&self) -> Models<CrdtGridRow> {
        self.inner.collection.clone()
    }

    /// Creates a live [`FlatTreeDataGridSource<CrdtGridRow>`] pre-populated with `columns`.
    pub fn to_flat_source(
        &self,
        columns: Vec<ColumnRef<CrdtGridRow>>,
    ) -> Rc<FlatTreeDataGridSource<CrdtGridRow>> {
        let source = FlatTreeDataGridSource::new(self.models());
        for col in columns {
            source.columns().add(col);
        }
        source
    }

    /// Builds an editable text column backed by CRDT column `column_key` (two-way setter writes CRDT ops).
    pub fn text_column(
        header: &str,
        column_key: &'static str,
        width: Option<GridLength>,
    ) -> ColumnRef<CrdtGridRow> {
        let accessor = Accessor::member(column_key, move |row: &Rc<CrdtGridRow>| {
            row.get_str(column_key)
        })
        .with_setter(move |row: &Rc<CrdtGridRow>, value: String| {
            let _ = row.set_cell(column_key, value);
        });
        TextColumn::new(
            Some(Rc::new(header.to_owned()) as BoxedValue),
            accessor,
            width,
            Some(ColumnOptions::default()),
            Some(column_key.to_owned()),
        )
    }

    /// Builds a read-only text column backed by CRDT column `column_key`.
    pub fn readonly_text_column(
        header: &str,
        column_key: &'static str,
        width: Option<GridLength>,
    ) -> ColumnRef<CrdtGridRow> {
        let accessor = Accessor::member(column_key, move |row: &Rc<CrdtGridRow>| {
            row.get_str(column_key)
        });
        TextColumn::new(
            Some(Rc::new(header.to_owned()) as BoxedValue),
            accessor,
            width,
            Some(ColumnOptions::default()),
            Some(column_key.to_owned()),
        )
    }

    /// Builds an editable checkbox column backed by boolean CRDT column `column_key`.
    pub fn check_box_column(
        header: &str,
        column_key: &'static str,
        width: Option<GridLength>,
    ) -> ColumnRef<CrdtGridRow> {
        let accessor = Accessor::member(column_key, move |row: &Rc<CrdtGridRow>| {
            row.get_bool(column_key)
        })
        .with_setter(move |row: &Rc<CrdtGridRow>, value: bool| {
            let _ = row.set_cell(column_key, value);
        });
        CheckBoxColumn::new(
            Some(Rc::new(header.to_owned()) as BoxedValue),
            accessor,
            width,
            Some(ColumnOptions::default()),
            Some(column_key.to_owned()),
        )
    }

    /// Returns the live row count.
    pub fn row_count(&self) -> usize {
        self.inner.rows.count()
    }

    /// Returns the row at visual index `index`.
    pub fn row_at(&self, index: usize) -> Option<Rc<CrdtGridRow>> {
        (index < self.inner.rows.count()).then(|| self.inner.rows.get(index))
    }

    /// Looks up a live row by stable [`ItemId`].
    pub fn row_by_id(&self, id: &ItemId) -> Option<Rc<CrdtGridRow>> {
        self.inner.by_id.borrow().get(id).cloned()
    }

    /// Appends a row to the end of the grid, returning its stable [`ItemId`].
    pub fn append_row(&self, cells: BTreeMap<String, CrdtValue>) -> Result<ItemId> {
        self.insert_row(self.row_count(), cells)
    }

    /// Inserts a row at `index`, returning its stable [`ItemId`].
    pub fn insert_row(&self, index: usize, cells: BTreeMap<String, CrdtValue>) -> Result<ItemId> {
        self.inner
            .session
            .table_insert_row(self.inner.table_name.as_str(), index, cells)
    }

    /// Sets one cell `(row_id, column) = value`.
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

    /// Moves `row_id` to `target_index` conflict-freely.
    pub fn move_row(&self, row_id: &ItemId, target_index: usize) -> Result<()> {
        self.inner.session.table_move_row(
            self.inner.table_name.as_str(),
            row_id.clone(),
            target_index,
        )?;
        Ok(())
    }

    /// Soft-deletes `row_id`.
    pub fn remove_row(&self, row_id: &ItemId) -> Result<()> {
        self.inner
            .session
            .table_remove_row(self.inner.table_name.as_str(), row_id.clone())?;
        Ok(())
    }

    /// Wires a [`TreeDataGridRowSelectionModel<CrdtGridRow>`] so local row selections are
    /// automatically broadcast by stable [`ItemId`] into multiplayer presence.
    pub fn bind_row_selection(
        &self,
        selection: &Rc<TreeDataGridRowSelectionModel<CrdtGridRow>>,
    ) -> GridSelectionPresenceGuard {
        let session = self.inner.session.clone();
        let weak_sel = Rc::downgrade(selection);
        let token = selection.add_state_changed(Rc::new(move || {
            let Some(sel) = weak_sel.upgrade() else {
                return;
            };
            let items_list = sel.base().selected_items();
            let count = ferroui_treedatagrid_core::selection::IReadOnlyList::count(&*items_list);
            let mut stable_ids = Vec::with_capacity(count);
            for i in 0..count {
                if let Some(row) =
                    ferroui_treedatagrid_core::selection::IReadOnlyList::get(&*items_list, i)
                {
                    stable_ids.push(row.id().as_str().to_owned());
                }
            }
            let _ = session.set_selection(PeerSelection {
                items: stable_ids,
                cell_range: None,
                bounds: Vec::new(),
            });
        }));
        let sel_clone = selection.clone();
        GridSelectionPresenceGuard {
            cleanup: Some(Box::new(move || sel_clone.remove_state_changed(token))),
        }
    }

    /// Wires a [`TreeDataGridCellSelectionModel<CrdtGridRow>`] so local cell focus and range
    /// selections are automatically broadcast by stable `(row_id, column_id)` into presence.
    pub fn bind_cell_selection(
        &self,
        source: &Rc<FlatTreeDataGridSource<CrdtGridRow>>,
        selection: &Rc<TreeDataGridCellSelectionModel<CrdtGridRow>>,
    ) -> GridSelectionPresenceGuard {
        let session = self.inner.session.clone();
        let grid_id = self.inner.table_name.as_str().to_owned();
        let weak_src = Rc::downgrade(source);
        let weak_sel = Rc::downgrade(selection);
        let token = selection.add_selection_changed(Rc::new(move |_| {
            let (Some(src), Some(sel)) = (weak_src.upgrade(), weak_sel.upgrade()) else {
                return;
            };
            let idx = sel.selected_index();
            if idx.column_index < 0 || idx.row_index.is_empty() {
                let _ = session.set_cursor(None);
                return;
            }
            let col_idx = idx.column_index as usize;
            let row_idx = idx.row_index.get(0) as usize;
            let cols = src.columns().to_vec();
            let col_id = cols
                .get(col_idx)
                .map(|c| c.id())
                .unwrap_or_else(|| col_idx.to_string());
            let items = src.items();
            if row_idx < items.count() {
                let row = items.get(row_idx);
                let _ = session.set_cursor(Some(PeerCursor::GridCell {
                    grid_id: grid_id.clone(),
                    row_id: row.id().as_str().to_owned(),
                    column_id: col_id.clone(),
                    editing: false,
                }));
                let anchor = sel.anchor_index();
                if anchor.column_index >= 0 && !anchor.row_index.is_empty() {
                    let a_row_idx = anchor.row_index.get(0) as usize;
                    let a_col_idx = anchor.column_index as usize;
                    if a_row_idx < items.count() {
                        let a_row = items.get(a_row_idx);
                        let a_col = cols
                            .get(a_col_idx)
                            .map(|c| c.id())
                            .unwrap_or_else(|| a_col_idx.to_string());
                        let _ = session.set_selection(PeerSelection {
                            items: vec![row.id().as_str().to_owned()],
                            cell_range: Some(GridSelectionRange {
                                grid_id: grid_id.clone(),
                                anchor_row: a_row.id().as_str().to_owned(),
                                anchor_column: a_col,
                                focus_row: row.id().as_str().to_owned(),
                                focus_column: col_id,
                            }),
                            bounds: Vec::new(),
                        });
                    }
                }
            }
        }));
        let sel_clone = selection.clone();
        GridSelectionPresenceGuard {
            cleanup: Some(Box::new(move || sel_clone.remove_selection_changed(token))),
        }
    }

    /// Resolves active remote peers' [`PeerCursor::GridCell`] cursors to live [`CellIndex`]
    /// coordinates inside `source` (even if local sorting or concurrent row insertions shifted indexes).
    pub fn resolve_peer_cells(
        &self,
        source: &Rc<FlatTreeDataGridSource<CrdtGridRow>>,
    ) -> Vec<ResolvedTreeDataGridPeerCell> {
        let peers = self
            .inner
            .session
            .grid_peers(self.inner.table_name.as_str());
        let cols = source.columns().to_vec();
        let rows = source.typed_rows();
        let mut out = Vec::new();
        for peer in peers {
            if let Some(PeerCursor::GridCell {
                grid_id,
                row_id,
                column_id,
                editing,
            }) = peer.cursor
            {
                if grid_id != self.inner.table_name.as_str() {
                    continue;
                }
                let col_idx = cols
                    .iter()
                    .position(|c| c.id() == column_id)
                    .or_else(|| column_id.parse::<usize>().ok().filter(|&i| i < cols.len()));
                let Some(col_idx) = col_idx else {
                    continue;
                };
                // Search materialized (possibly sorted) rows in `source` by stable row_id.
                let row_count = IRows::count(&*rows);
                for r_idx in 0..row_count {
                    let row_obj = IRows::get(&*rows, r_idx);
                    if let Some(boxed) = row_obj.model() {
                        if let Some(model) = boxed.downcast_ref::<CrdtGridRow>() {
                            if model.id().as_str() == row_id {
                                let model_path =
                                    IRows::row_index_to_model_index(&*rows, r_idx as i32);
                                let model_path = if model_path.is_empty() {
                                    IndexPath::new(r_idx as i32)
                                } else {
                                    model_path
                                };
                                out.push(ResolvedTreeDataGridPeerCell {
                                    identity: peer.identity.clone(),
                                    stable_row_id: row_id.clone(),
                                    column_id: column_id.clone(),
                                    cell_index: CellIndex::new(col_idx as i32, model_path),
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
                    .filter_map(|(id, cols)| {
                        by_id
                            .get(id)
                            .map(|row| (row.clone(), tbl.row_cells(id), cols.clone()))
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

        reconcile_list(
            &self.inner.rows,
            &self.inner.by_id,
            target,
            |id, cells| {
                CrdtGridRow::new(
                    id,
                    self.inner.table_name.clone(),
                    self.inner.session.clone(),
                    cells,
                )
            },
            |row, cells| {
                let dirty = diff_cell_keys(&row.cells.borrow(), &cells);
                if !dirty.is_empty() {
                    row.apply_doc_cells(cells, &dirty);
                }
            },
        );
    }
}

// ================================================================================================
// Hierarchical TreeDataGrid CRDT Model (Kleppmann cycle-free MoveTree)
// ================================================================================================

/// A single replicated hierarchical node for [`HierarchicalTreeDataGridSource<CrdtTreeRow>`].
pub struct CrdtTreeRow {
    id: NodeId,
    tree: Rc<String>,
    session: MultiplayerSession,
    fields: RefCell<BTreeMap<String, CrdtValue>>,
    children: Rc<FerroList<Rc<CrdtTreeRow>>>,
    property_changed: Event<str>,
}

impl PartialEq for CrdtTreeRow {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.tree == other.tree
    }
}

impl std::fmt::Debug for CrdtTreeRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CrdtTreeRow")
            .field("id", &self.id)
            .field("fields", &*self.fields.borrow())
            .field("children", &self.children.count())
            .finish()
    }
}

impl INotifyPropertyChanged for CrdtTreeRow {
    fn property_changed(&self) -> &Event<str> {
        &self.property_changed
    }
}

impl IBindableIndexer for CrdtTreeRow {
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
        let field = arguments
            .first()
            .and_then(|v| v.downcast_ref::<String>())
            .ok_or_else(|| BindingError::message("CrdtTreeRow indexer expects a String key"))?;
        Ok(self.fields.borrow().get(field).and_then(crdt_to_boxed_val))
    }
    fn set(
        &self,
        arguments: &[BoxedValue],
        value: Option<&BoxedValue>,
    ) -> std::result::Result<bool, BindingError> {
        let field = arguments
            .first()
            .and_then(|v| v.downcast_ref::<String>())
            .ok_or_else(|| BindingError::message("CrdtTreeRow indexer expects a String key"))?;
        self.set_field(field.as_str(), boxed_to_crdt_val(value))
            .map_err(|e| BindingError::message(e.to_string()))?;
        Ok(true)
    }
}

impl CrdtTreeRow {
    fn new(
        id: NodeId,
        tree: Rc<String>,
        session: MultiplayerSession,
        fields: BTreeMap<String, CrdtValue>,
    ) -> Rc<Self> {
        register_treedatagrid_model_types();
        Rc::new(Self {
            id,
            tree,
            session,
            fields: RefCell::new(fields),
            children: Rc::new(FerroList::new()),
            property_changed: Event::new(),
        })
    }

    /// Returns this node's stable CRDT [`NodeId`].
    #[inline]
    pub fn id(&self) -> &NodeId {
        &self.id
    }

    /// Returns the notifying child collection for [`HierarchicalExpanderColumn`].
    pub fn children_models(&self) -> Models<CrdtTreeRow> {
        self.children.clone()
    }

    /// Returns the live count of direct children.
    pub fn child_count(&self) -> usize {
        self.children.count()
    }

    /// Returns `true` if this node currently has at least one live child.
    pub fn has_children(&self) -> bool {
        !self.children.is_empty()
    }

    /// Reads a raw field value.
    pub fn get(&self, field: &str) -> Option<CrdtValue> {
        self.fields.borrow().get(field).cloned()
    }

    /// Reads a field formatted as a string.
    pub fn get_str(&self, field: &str) -> String {
        self.fields
            .borrow()
            .get(field)
            .map(CrdtValue::to_display_string)
            .unwrap_or_default()
    }

    /// Reads a boolean field (defaults to `false`).
    pub fn get_bool(&self, field: &str) -> bool {
        self.fields
            .borrow()
            .get(field)
            .and_then(CrdtValue::as_bool)
            .unwrap_or(false)
    }

    /// Reads an `i64` field (defaults to `0`).
    pub fn get_i64(&self, field: &str) -> i64 {
        self.fields
            .borrow()
            .get(field)
            .and_then(CrdtValue::as_i64)
            .unwrap_or(0)
    }

    /// Reads an `f64` field (defaults to `0.0`).
    pub fn get_f64(&self, field: &str) -> f64 {
        self.fields
            .borrow()
            .get(field)
            .and_then(CrdtValue::as_f64)
            .unwrap_or(0.0)
    }

    /// Writes a field directly into the backing CRDT MoveTree (undoable & broadcast).
    pub fn set_field(&self, field: impl Into<String>, value: impl IntoCrdtValue) -> Result<()> {
        self.session.tree_set_field(
            self.tree.as_str(),
            self.id.clone(),
            field,
            value.into_crdt_value(),
        )?;
        Ok(())
    }

    fn apply_doc_fields(&self, updated: BTreeMap<String, CrdtValue>, dirty: &BTreeSet<String>) {
        *self.fields.borrow_mut() = updated;
        if dirty.is_empty() {
            return;
        }
        for field in dirty {
            self.property_changed.raise(field.as_str());
        }
        self.property_changed.raise(INDEXER_NAME);
    }
}

struct HierarchicalGridInner {
    session: MultiplayerSession,
    tree_name: Rc<String>,
    roots: Rc<FerroList<Rc<CrdtTreeRow>>>,
    by_id: RefCell<BTreeMap<NodeId, Rc<CrdtTreeRow>>>,
    listener_token: Cell<Option<ListenerToken>>,
}

impl Drop for HierarchicalGridInner {
    fn drop(&mut self) {
        if let Some(token) = self.listener_token.take() {
            self.session.unsubscribe_changes(token);
        }
    }
}

/// First-class CRDT-backed hierarchical model for [`HierarchicalTreeDataGridSource<CrdtTreeRow>`],
/// powered by Kleppmann's cycle-free [`crate::MoveTree`] CRDT.
#[derive(Clone)]
pub struct CrdtHierarchicalGridModel {
    inner: Rc<HierarchicalGridInner>,
}

impl CrdtHierarchicalGridModel {
    /// Connects a collaborative hierarchical TreeDataGrid model to `tree_name` inside `session`.
    pub fn new(session: MultiplayerSession, tree_name: impl Into<String>) -> Self {
        register_treedatagrid_model_types();
        let tree_name = Rc::new(tree_name.into());
        let roots = Rc::new(FerroList::<Rc<CrdtTreeRow>>::new());
        let inner = Rc::new(HierarchicalGridInner {
            session: session.clone(),
            tree_name: tree_name.clone(),
            roots,
            by_id: RefCell::new(BTreeMap::new()),
            listener_token: Cell::new(None),
        });
        let model = Self { inner };
        model.reconcile_full();

        let weak = Rc::downgrade(&model.inner);
        let watched = tree_name;
        let token = session.subscribe_changes(move |changes: &ChangeSet| {
            let Some(inner) = weak.upgrade() else {
                return;
            };
            if let Some(delta) = changes.trees.get(watched.as_str()) {
                let model = CrdtHierarchicalGridModel { inner };
                model.apply_delta(delta);
            }
        });
        model.inner.listener_token.set(Some(token));
        model
    }

    /// Returns the CRDT MoveTree name.
    pub fn tree_name(&self) -> &str {
        self.inner.tree_name.as_str()
    }

    /// Returns the underlying [`MultiplayerSession`].
    pub fn session(&self) -> &MultiplayerSession {
        &self.inner.session
    }

    /// Returns the notifying root `Models<CrdtTreeRow>` for [`HierarchicalTreeDataGridSource::new`].
    pub fn root_models(&self) -> Models<CrdtTreeRow> {
        self.inner.roots.clone()
    }

    /// Creates a live [`HierarchicalTreeDataGridSource<CrdtTreeRow>`] pre-populated with `columns`.
    pub fn to_hierarchical_source(
        &self,
        columns: Vec<ColumnRef<CrdtTreeRow>>,
    ) -> Rc<HierarchicalTreeDataGridSource<CrdtTreeRow>> {
        let source = HierarchicalTreeDataGridSource::new(self.root_models());
        for col in columns {
            source.columns().add(col);
        }
        source
    }

    /// Builds an editable text column for [`CrdtTreeRow`].
    pub fn text_column(
        header: &str,
        field_key: &'static str,
        width: Option<GridLength>,
    ) -> ColumnRef<CrdtTreeRow> {
        let accessor = Accessor::member(field_key, move |row: &Rc<CrdtTreeRow>| {
            row.get_str(field_key)
        })
        .with_setter(move |row: &Rc<CrdtTreeRow>, value: String| {
            let _ = row.set_field(field_key, value);
        });
        TextColumn::new(
            Some(Rc::new(header.to_owned()) as BoxedValue),
            accessor,
            width,
            Some(ColumnOptions::default()),
            Some(field_key.to_owned()),
        )
    }

    /// Builds a read-only text column for [`CrdtTreeRow`].
    pub fn readonly_text_column(
        header: &str,
        field_key: &'static str,
        width: Option<GridLength>,
    ) -> ColumnRef<CrdtTreeRow> {
        let accessor = Accessor::member(field_key, move |row: &Rc<CrdtTreeRow>| {
            row.get_str(field_key)
        });
        TextColumn::new(
            Some(Rc::new(header.to_owned()) as BoxedValue),
            accessor,
            width,
            Some(ColumnOptions::default()),
            Some(field_key.to_owned()),
        )
    }

    /// Builds an editable checkbox column for [`CrdtTreeRow`].
    pub fn check_box_column(
        header: &str,
        field_key: &'static str,
        width: Option<GridLength>,
    ) -> ColumnRef<CrdtTreeRow> {
        let accessor = Accessor::member(field_key, move |row: &Rc<CrdtTreeRow>| {
            row.get_bool(field_key)
        })
        .with_setter(move |row: &Rc<CrdtTreeRow>, value: bool| {
            let _ = row.set_field(field_key, value);
        });
        CheckBoxColumn::new(
            Some(Rc::new(header.to_owned()) as BoxedValue),
            accessor,
            width,
            Some(ColumnOptions::default()),
            Some(field_key.to_owned()),
        )
    }

    /// Wraps `inner` in a [`HierarchicalExpanderColumn<CrdtTreeRow>`] wired to `CrdtTreeRow`'s
    /// live CRDT child collection and `HasChildren` notifier.
    pub fn expander_column(inner: ColumnRef<CrdtTreeRow>) -> ColumnRef<CrdtTreeRow> {
        let has_children =
            Accessor::member("HasChildren", |row: &Rc<CrdtTreeRow>| row.has_children());
        HierarchicalExpanderColumn::new(
            inner,
            |row: &Rc<CrdtTreeRow>| Some(row.children_models()),
            Some(has_children),
            None,
            None,
        )
    }

    /// Inserts a top-level root node at `index`, returning its stable [`NodeId`].
    pub fn insert_root(&self, index: usize, fields: BTreeMap<String, CrdtValue>) -> Result<NodeId> {
        self.inner.session.tree_insert_node(
            self.inner.tree_name.as_str(),
            TreeParent::Root,
            index,
            fields,
        )
    }

    /// Inserts a child node under `parent` at `index`, returning its stable [`NodeId`].
    pub fn insert_child(
        &self,
        parent: &NodeId,
        index: usize,
        fields: BTreeMap<String, CrdtValue>,
    ) -> Result<NodeId> {
        self.inner.session.tree_insert_node(
            self.inner.tree_name.as_str(),
            TreeParent::Node(parent.clone()),
            index,
            fields,
        )
    }

    /// Moves or reparents `node_id` under `new_parent` at `index` (guaranteed cycle-free!).
    pub fn move_node(&self, node_id: &NodeId, new_parent: TreeParent, index: usize) -> Result<()> {
        self.inner.session.tree_move_node(
            self.inner.tree_name.as_str(),
            node_id.clone(),
            new_parent,
            index,
        )?;
        Ok(())
    }

    /// Soft-deletes `node_id` (moves to `TreeParent::Trash`, undoable without losing subtree edits).
    pub fn remove_node(&self, node_id: &NodeId) -> Result<()> {
        self.inner
            .session
            .tree_remove_node(self.inner.tree_name.as_str(), node_id.clone())?;
        Ok(())
    }

    /// Sets one field on `node_id`.
    pub fn set_field(
        &self,
        node_id: &NodeId,
        field: impl Into<String>,
        value: impl IntoCrdtValue,
    ) -> Result<()> {
        self.inner.session.tree_set_field(
            self.inner.tree_name.as_str(),
            node_id.clone(),
            field,
            value.into_crdt_value(),
        )?;
        Ok(())
    }

    /// Looks up a live row node by stable [`NodeId`].
    pub fn node_by_id(&self, id: &NodeId) -> Option<Rc<CrdtTreeRow>> {
        self.inner.by_id.borrow().get(id).cloned()
    }

    /// Returns the live hierarchical [`IndexPath`] of `node_id`, surviving reparenting and moves.
    pub fn index_path_of(&self, node_id: &NodeId) -> Option<IndexPath> {
        let tree_name = self.inner.tree_name.clone();
        self.inner.session.with_doc_mut(|doc| {
            doc.tree_mut(tree_name.as_str())
                .index_path(node_id)
                .map(|path| {
                    let i32s: Vec<i32> = path.into_iter().map(|i| i as i32).collect();
                    IndexPath::from_indexes(&i32s)
                })
        })
    }

    /// Resolves a hierarchical [`IndexPath`] to its live [`CrdtTreeRow`].
    pub fn node_at_path(&self, path: &IndexPath) -> Option<Rc<CrdtTreeRow>> {
        if path.is_empty() {
            return None;
        }
        let indexes: Vec<usize> = (0..path.count()).map(|i| path.get(i) as usize).collect();
        let tree_name = self.inner.tree_name.clone();
        let id = self
            .inner
            .session
            .with_doc_mut(|doc| doc.tree_mut(tree_name.as_str()).node_at_path(&indexes))?;
        self.node_by_id(&id)
    }

    /// Wires a [`TreeDataGridRowSelectionModel<CrdtTreeRow>`] so local row selections are
    /// automatically broadcast by stable [`NodeId`] into multiplayer presence.
    pub fn bind_row_selection(
        &self,
        selection: &Rc<TreeDataGridRowSelectionModel<CrdtTreeRow>>,
    ) -> GridSelectionPresenceGuard {
        let session = self.inner.session.clone();
        let weak_sel = Rc::downgrade(selection);
        let token = selection.add_state_changed(Rc::new(move || {
            let Some(sel) = weak_sel.upgrade() else {
                return;
            };
            let items_list = sel.base().selected_items();
            let count = ferroui_treedatagrid_core::selection::IReadOnlyList::count(&*items_list);
            let mut stable_ids = Vec::with_capacity(count);
            for i in 0..count {
                if let Some(node) =
                    ferroui_treedatagrid_core::selection::IReadOnlyList::get(&*items_list, i)
                {
                    stable_ids.push(node.id().as_str().to_owned());
                }
            }
            let _ = session.set_selection(PeerSelection {
                items: stable_ids,
                cell_range: None,
                bounds: Vec::new(),
            });
        }));
        let sel_clone = selection.clone();
        GridSelectionPresenceGuard {
            cleanup: Some(Box::new(move || sel_clone.remove_state_changed(token))),
        }
    }

    /// Wires a [`TreeDataGridCellSelectionModel<CrdtTreeRow>`] to broadcast local cell focus and
    /// range selections by stable `(node_id, column_id)`.
    pub fn bind_cell_selection(
        &self,
        source: &Rc<HierarchicalTreeDataGridSource<CrdtTreeRow>>,
        selection: &Rc<TreeDataGridCellSelectionModel<CrdtTreeRow>>,
    ) -> GridSelectionPresenceGuard {
        let session = self.inner.session.clone();
        let grid_id = self.inner.tree_name.as_str().to_owned();
        let weak_src = Rc::downgrade(source);
        let weak_sel = Rc::downgrade(selection);
        let token = selection.add_selection_changed(Rc::new(move |_| {
            let (Some(src), Some(sel)) = (weak_src.upgrade(), weak_sel.upgrade()) else {
                return;
            };
            let idx = sel.selected_index();
            if idx.column_index < 0 || idx.row_index.is_empty() {
                let _ = session.set_cursor(None);
                return;
            }
            let col_idx = idx.column_index as usize;
            let cols = src.columns().to_vec();
            let col_id = cols
                .get(col_idx)
                .map(|c| c.id())
                .unwrap_or_else(|| col_idx.to_string());
            if let Some(node) = src.try_get_model_at(&idx.row_index) {
                let _ = session.set_cursor(Some(PeerCursor::GridCell {
                    grid_id: grid_id.clone(),
                    row_id: node.id().as_str().to_owned(),
                    column_id: col_id.clone(),
                    editing: false,
                }));
                let anchor = sel.anchor_index();
                if anchor.column_index >= 0 && !anchor.row_index.is_empty() {
                    let a_col_idx = anchor.column_index as usize;
                    if let Some(a_node) = src.try_get_model_at(&anchor.row_index) {
                        let a_col = cols
                            .get(a_col_idx)
                            .map(|c| c.id())
                            .unwrap_or_else(|| a_col_idx.to_string());
                        let _ = session.set_selection(PeerSelection {
                            items: vec![node.id().as_str().to_owned()],
                            cell_range: Some(GridSelectionRange {
                                grid_id: grid_id.clone(),
                                anchor_row: a_node.id().as_str().to_owned(),
                                anchor_column: a_col,
                                focus_row: node.id().as_str().to_owned(),
                                focus_column: col_id,
                            }),
                            bounds: Vec::new(),
                        });
                    }
                }
            }
        }));
        let sel_clone = selection.clone();
        GridSelectionPresenceGuard {
            cleanup: Some(Box::new(move || sel_clone.remove_selection_changed(token))),
        }
    }

    /// Resolves active remote peers' [`PeerCursor::GridCell`] cursors to live hierarchical
    /// [`CellIndex`] paths inside `source`, automatically tracking reparented subtrees.
    pub fn resolve_peer_cells(
        &self,
        source: &Rc<HierarchicalTreeDataGridSource<CrdtTreeRow>>,
    ) -> Vec<ResolvedTreeDataGridPeerCell> {
        let peers = self.inner.session.grid_peers(self.inner.tree_name.as_str());
        let cols = source.columns().to_vec();
        let mut out = Vec::new();
        for peer in peers {
            if let Some(PeerCursor::GridCell {
                grid_id,
                row_id,
                column_id,
                editing,
            }) = peer.cursor
            {
                if grid_id != self.inner.tree_name.as_str() {
                    continue;
                }
                let col_idx = cols
                    .iter()
                    .position(|c| c.id() == column_id)
                    .or_else(|| column_id.parse::<usize>().ok().filter(|&i| i < cols.len()));
                let Some(col_idx) = col_idx else {
                    continue;
                };
                let node_id = NodeId::from(row_id.clone());
                if let Some(path) = self.index_path_of(&node_id) {
                    out.push(ResolvedTreeDataGridPeerCell {
                        identity: peer.identity.clone(),
                        stable_row_id: row_id,
                        column_id,
                        cell_index: CellIndex::new(col_idx as i32, path),
                        editing,
                    });
                }
            }
        }
        out
    }

    fn apply_delta(&self, delta: &TreeDelta) {
        if delta.structure_changed {
            self.reconcile_full();
        }
        if !delta.modified_fields.is_empty() {
            let tree_name = self.inner.tree_name.clone();
            let updates = self.inner.session.with_doc(|doc| {
                let Some(tr) = doc.tree(tree_name.as_str()) else {
                    return Vec::new();
                };
                let by_id = self.inner.by_id.borrow();
                delta
                    .modified_fields
                    .iter()
                    .filter_map(|(id, fields)| {
                        by_id.get(id).map(|row| {
                            let map = tr.fields(id).map(|m| m.to_live_map()).unwrap_or_default();
                            (row.clone(), map, fields.clone())
                        })
                    })
                    .collect()
            });
            for (row, fields, dirty) in updates {
                row.apply_doc_fields(fields, &dirty);
            }
        }
    }

    fn reconcile_full(&self) {
        let tree_name = self.inner.tree_name.clone();
        // Snapshot the entire live forest structure from the MoveTree CRDT.
        let (roots_ids, child_map, field_map) = self.inner.session.with_doc_mut(|doc| {
            let tree = doc.tree_mut(tree_name.as_str());
            let records = tree.live_nodes_preorder();
            let roots = tree.roots();
            let mut kids = BTreeMap::new();
            let mut fields = BTreeMap::new();
            for rec in records {
                let c = tree.children_of(&TreeParent::Node(rec.id.clone()));
                kids.insert(rec.id.clone(), c);
                fields.insert(rec.id, rec.fields.to_live_map());
            }
            (roots, kids, fields)
        });

        let live_set: BTreeSet<NodeId> = field_map.keys().cloned().collect();

        // Update `by_id` and collect planned field/list mutations, then drop the `by_id` borrow
        // BEFORE raising any INotifyPropertyChanged or FerroList collection events (re-entrancy safe).
        let (field_updates, target_roots, target_children) = {
            let mut by_id = self.inner.by_id.borrow_mut();
            let mut pending_field_updates = Vec::new();

            for (id, fields) in field_map {
                if let Some(existing) = by_id.get(&id).cloned() {
                    let dirty = diff_cell_keys(&existing.fields.borrow(), &fields);
                    if !dirty.is_empty() {
                        pending_field_updates.push((existing, fields, dirty));
                    }
                } else {
                    let row = CrdtTreeRow::new(
                        id.clone(),
                        self.inner.tree_name.clone(),
                        self.inner.session.clone(),
                        fields,
                    );
                    by_id.insert(id, row);
                }
            }

            // Prune dead/trashed nodes from the lookup map.
            by_id.retain(|id, _| live_set.contains(id));

            let target_roots: Vec<Rc<CrdtTreeRow>> = roots_ids
                .iter()
                .filter_map(|id| by_id.get(id).cloned())
                .collect();
            let target_children: Vec<(Rc<CrdtTreeRow>, bool, Vec<Rc<CrdtTreeRow>>)> = child_map
                .into_iter()
                .filter_map(|(node_id, kid_ids)| {
                    let node = by_id.get(&node_id)?.clone();
                    let had_children = node.has_children();
                    let kids = kid_ids
                        .iter()
                        .filter_map(|id| by_id.get(id).cloned())
                        .collect();
                    Some((node, had_children, kids))
                })
                .collect();

            (pending_field_updates, target_roots, target_children)
        };

        for (node, fields, dirty) in field_updates {
            node.apply_doc_fields(fields, &dirty);
        }

        // Two-phase reconciliation: remove detached/moved children everywhere FIRST so a
        // reparented node never transiently appears under two parents simultaneously.
        remove_absent_row_refs(&self.inner.roots, &target_roots);
        for (node, _, kids) in &target_children {
            remove_absent_row_refs(&node.children, kids);
        }

        // Pass 2: insertions and in-place moves.
        insert_and_order_row_refs(&self.inner.roots, &target_roots);
        for (node, had_children, kids) in target_children {
            insert_and_order_row_refs(&node.children, &kids);
            if node.has_children() != had_children {
                node.property_changed.raise("HasChildren");
            }
        }
    }
}

fn diff_cell_keys(
    existing: &BTreeMap<String, CrdtValue>,
    updated: &BTreeMap<String, CrdtValue>,
) -> BTreeSet<String> {
    let mut dirty = BTreeSet::new();
    for (k, v) in updated {
        if existing.get(k) != Some(v) {
            dirty.insert(k.clone());
        }
    }
    for k in existing.keys() {
        if !updated.contains_key(k) {
            dirty.insert(k.clone());
        }
    }
    dirty
}

fn remove_absent_row_refs<R: PartialEq + 'static>(list: &FerroList<Rc<R>>, target: &[Rc<R>]) {
    let mut to_remove = Vec::new();
    for i in 0..list.count() {
        let item = list.get(i);
        if !target.iter().any(|t| Rc::ptr_eq(t, &item)) {
            to_remove.push(i);
        }
    }
    for idx in to_remove.into_iter().rev() {
        list.remove_at(idx);
    }
}

fn insert_and_order_row_refs<R: PartialEq + 'static>(list: &FerroList<Rc<R>>, target: &[Rc<R>]) {
    for (target_idx, item) in target.iter().enumerate() {
        let existing_pos = (0..list.count()).find(|&i| Rc::ptr_eq(&list.get(i), item));
        match existing_pos {
            Some(cur) if cur == target_idx => {}
            Some(cur) => list.move_item(cur, target_idx),
            None => list.insert(target_idx, item.clone()),
        }
    }
}

fn reconcile_list<Row, Id, Data>(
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

    // Remove dead entries from `by_id` BEFORE raising FerroList notifications so re-entrant
    // collection listeners querying `row_by_id(...)` never panic or see stale rows.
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

    for (target_idx, (id, data)) in target.into_iter().enumerate() {
        let existing = by_id.borrow().get(&id).cloned();
        if let Some(existing) = existing {
            update_row(&existing, data);
            let current_pos = (0..list.count()).find(|&i| Rc::ptr_eq(&list.get(i), &existing));
            match current_pos {
                Some(cur) if cur == target_idx => {}
                Some(cur) => list.move_item(cur, target_idx),
                None => list.insert(target_idx, existing),
            }
        } else {
            let row = make_row(id.clone(), data);
            by_id.borrow_mut().insert(id, row.clone());
            list.insert(target_idx, row);
        }
    }

    let _ = std::any::TypeId::of::<NotifyCollectionChangedEventArgs<'static, Rc<Row>>>();
}
