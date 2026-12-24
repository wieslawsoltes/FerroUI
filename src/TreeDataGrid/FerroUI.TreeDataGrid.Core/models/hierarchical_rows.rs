//! `Models/HierarchicalRows.cs`: the rows of a hierarchical source, flattened: each expanded row
//! followed by the rows of its children.

use super::sortable_rows_base::{SortableRowsBase, SortableRowsChangedArgs};
use super::{
    Comparison, HierarchicalRow, IExpanderColumn, IExpanderRow, IExpanderRowController, IRows, RowRef, RowsChangedArgs,
    RowsChangedEvent, RowsChangedHandler,
};
use crate::accessor::TreeModel;
use crate::model_collection::Models;
use crate::{IndexPath, TreeDataGridItemsSourceView};
use ferroui_base::collections::NotifyCollectionChangedAction;
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::{Rc, Weak};

/// How far apart the numbers of the rows are. A row that comes between two others takes half of
/// what is between them, so all are numbered again after 32 rows that each came beside the last.
const ORDER_STEP: u64 = 1 << 32;

type RootRows<M> = SortableRowsBase<M, Rc<HierarchicalRow<M>>>;

/// The typed row of an untyped row of a hierarchical source.
pub fn as_hierarchical_row<M: TreeModel>(row: &RowRef) -> Option<Rc<HierarchicalRow<M>>> {
    let any: Rc<dyn Any> = row.clone();
    any.downcast::<HierarchicalRow<M>>().ok()
}

/// The flattened rows of a hierarchical source.
pub struct HierarchicalRows<M: TreeModel> {
    weak_self: Weak<Self>,
    controller: Weak<dyn IExpanderRowController<M>>,
    roots: RefCell<Option<Rc<RootRows<M>>>>,
    expander_column: Rc<dyn IExpanderColumn<M>>,
    // The rows shown, depth first. The list is shared with the arguments of the changes it raises
    // (a snapshot: a clone of the `Rc`), so that the rows of a change are not copied for it; a
    // change while a snapshot is held copies the list first (`Rc::make_mut`).
    flattened_rows: RefCell<Rc<Vec<RowRef>>>,
    // The indent of each flattened row (a row keeps its indent), read by the scans of the
    // descendants of a row without reaching the rows.
    flattened_indents: RefCell<Vec<i32>>,
    // The rows shown that have no number yet: the place of the first, and how many follow each other there. They get theirs when one of them is looked
    // for, or when others come, so rows that are shown and hidden again cost no write to each.
    unnumbered: Cell<(usize, usize)>,
    comparison: RefCell<Option<Comparison<M>>>,
    ignore_collection_changes: Cell<bool>,
    changed: RowsChangedEvent,
    /// The rows a search has looked at, for the tests.
    #[cfg(test)]
    pub(crate) rows_looked_at: Cell<usize>,
    /// The rows that got a number, for the tests.
    #[cfg(test)]
    pub(crate) rows_numbered: Cell<usize>,
}

impl<M: TreeModel> HierarchicalRows<M> {
    pub fn new(
        controller: Weak<dyn IExpanderRowController<M>>,
        items: Rc<TreeDataGridItemsSourceView<M>>,
        expander_column: Rc<dyn IExpanderColumn<M>>,
        comparison: Option<Comparison<M>>,
    ) -> Rc<Self> {
        let this = Rc::new_cyclic(|weak_self: &Weak<Self>| Self {
            weak_self: weak_self.clone(),
            controller,
            roots: RefCell::new(None),
            expander_column,
            flattened_rows: RefCell::new(Rc::new(Vec::new())),
            flattened_indents: RefCell::new(Vec::new()),
            unnumbered: Cell::default(),
            comparison: RefCell::new(comparison.clone()),
            ignore_collection_changes: Cell::new(false),
            changed: RowsChangedEvent::default(),
            #[cfg(test)]
            rows_looked_at: Cell::new(0),
            #[cfg(test)]
            rows_numbered: Cell::new(0),
        });
        let owner = Rc::downgrade(&this);
        let roots = RootRows::new(items, comparison, move |model_index, model| {
            let owner = owner.upgrade().expect("the rows of the roots");
            let comparison = owner.comparison.borrow().clone();
            let controller: Weak<dyn IExpanderRowController<M>> = owner.weak_self.clone();
            HierarchicalRow::new(
                controller,
                owner.expander_column.clone(),
                IndexPath::new(model_index),
                model,
                comparison,
            )
        });
        let owner = Rc::downgrade(&this);
        roots.add_collection_changed(Rc::new(move |e: &SortableRowsChangedArgs<'_, Rc<HierarchicalRow<M>>>| {
            if let Some(owner) = owner.upgrade() {
                let new_items: Vec<RowRef> = e.new_items.iter().map(|r| r.clone() as RowRef).collect();
                let old_items: Vec<RowRef> = e.old_items.iter().map(|r| r.clone() as RowRef).collect();
                owner.on_collection_changed(
                    None,
                    &RowsChangedArgs {
                        action: e.action,
                        new_items: &new_items,
                        old_items: &old_items,
                        new_starting_index: e.new_starting_index,
                        old_starting_index: e.old_starting_index,
                    },
                );
            }
        }));
        *this.roots.borrow_mut() = Some(roots);
        this.initialize_rows();
        this
    }

    fn roots(&self) -> Rc<RootRows<M>> {
        self.roots.borrow().clone().expect("the root rows")
    }

    /// The row at `index`.
    pub fn get_typed(&self, index: usize) -> Rc<HierarchicalRow<M>> {
        Self::typed(&self.flattened_rows.borrow()[index]).this()
    }

    /// The rows.
    pub fn to_vec_typed(&self) -> Vec<Rc<HierarchicalRow<M>>> {
        self.flattened_rows.borrow().iter().map(|row| Self::typed(row).this()).collect()
    }

    /// A flattened row as the hierarchical row it is.
    #[inline]
    fn typed(row: &RowRef) -> &HierarchicalRow<M> {
        row.as_any().downcast_ref::<HierarchicalRow<M>>().expect("a hierarchical row")
    }

    /// The flattened rows, to change (copied first while a snapshot of them is held).
    fn rows_mut(&self) -> std::cell::RefMut<'_, Vec<RowRef>> {
        std::cell::RefMut::map(self.flattened_rows.borrow_mut(), Rc::make_mut)
    }

    /// The root rows, in sorted order.
    pub fn root_rows(&self) -> Vec<Rc<HierarchicalRow<M>>> {
        self.roots().to_vec()
    }

    /// Releases the rows (`Dispose`).
    pub fn dispose(&self) {
        self.ignore_collection_changes.set(true);
        self.roots().dispose();
    }

    /// Expands the rows on the way to the model at `index` (`Expand`).
    pub fn expand(&self, index: &IndexPath) {
        let mut rows: Option<Rc<RootRows<M>>> = Some(self.roots());
        for i in 0..index.count() {
            let Some(current) = rows.take() else {
                break;
            };
            match Self::find_row(&current, index.get(i)) {
                Some(row) => {
                    row.set_is_expanded(true);
                    rows = row.expanded_child_rows();
                }
                None => break,
            }
        }
    }

    /// The row of `rows` whose model index is `model_index`.
    fn find_row(rows: &RootRows<M>, model_index: i32) -> Option<Rc<HierarchicalRow<M>>> {
        rows.get_or_create_rows();
        rows.row_of_model(model_index)
    }

    /// Expands or collapses the rows below `row` (all rows: `None`) by `predicate`, with one reset
    /// notification (`ExpandCollapseRecursive`).
    pub fn expand_collapse_recursive(&self, predicate: &dyn Fn(&Rc<M>) -> bool, row: Option<&Rc<HierarchicalRow<M>>>) {
        self.ignore_collection_changes.set(true);
        if let Some(row) = row {
            row.set_is_expanded(predicate(row.model()));
        }
        let children = match row {
            None => Some(self.roots().to_vec()),
            Some(row) => row.children(),
        };
        if let Some(children) = children {
            Self::expand_collapse_recursive_core(&children, predicate);
        }
        self.ignore_collection_changes.set(false);
        self.rows_mut().clear();
        self.unnumbered.take();
        self.flattened_indents.borrow_mut().clear();
        self.initialize_rows();
        self.raise_reset();
    }

    /// Collapses the row of the model at `index` (`Collapse`).
    pub fn collapse(&self, index: &IndexPath) {
        let count = index.count();
        let mut rows: Option<Rc<RootRows<M>>> = Some(self.roots());
        for i in 0..count {
            let Some(current) = rows.take() else {
                break;
            };
            match Self::find_row(&current, index.get(i)) {
                Some(row) => {
                    if i == count - 1 {
                        row.set_is_expanded(false);
                    }
                    rows = row.expanded_child_rows();
                }
                None => break,
            }
        }
    }

    /// The model indexes of the expanded rows, those of collapsed parents included.
    pub fn get_expanded_model_indexes(&self) -> Vec<IndexPath> {
        fn add_expanded<M: TreeModel>(rows: &[Rc<HierarchicalRow<M>>], result: &mut Vec<IndexPath>) {
            for row in rows {
                if row.is_expanded() {
                    result.push(row.model_index_path());
                }
                if let Some(children) = row.materialized_children() {
                    add_expanded(&children, result);
                }
            }
        }
        let mut result = Vec::new();
        add_expanded(&self.roots().to_vec(), &mut result);
        result
    }

    /// Shows the models of another view, with one reset notification.
    pub fn set_items(&self, items: Rc<TreeDataGridItemsSourceView<M>>) {
        self.ignore_collection_changes.set(true);
        self.roots().set_items(items);
        self.ignore_collection_changes.set(false);
        self.rows_mut().clear();
        self.unnumbered.take();
        self.flattened_indents.borrow_mut().clear();
        self.initialize_rows();
        self.raise_reset();
    }

    /// Sorts the rows.
    pub fn sort(&self, comparison: Option<Comparison<M>>) {
        *self.comparison.borrow_mut() = comparison.clone();
        self.roots().sort(comparison.clone());
        self.rows_mut().clear();
        self.unnumbered.take();
        self.flattened_indents.borrow_mut().clear();
        self.initialize_rows();
        self.raise_reset();
        for row in self.roots().to_vec() {
            row.sort_children(comparison.clone());
        }
    }

    /// The row index of the parent of the model at `model_index`.
    pub fn get_parent_row_index(&self, model_index: &IndexPath) -> i32 {
        self.model_index_to_row_index_core(&model_index.parent())
    }

    fn model_index_to_row_index_core(&self, model_index: &IndexPath) -> i32 {
        if *model_index == IndexPath::UNSELECTED {
            return -1;
        }
        self.index_of_path(model_index).map_or(-1, |i| i as i32)
    }

    /// The row index of the model at `model_index`, searched from `from_row_index`; `Some(-1)` for
    /// the empty path (the roots), `None` when the model has no row.
    pub fn try_get_row_index(&self, model_index: &IndexPath, from_row_index: usize) -> Option<i32> {
        if model_index.count() == 0 {
            return Some(-1);
        }
        self.index_of_path(model_index).filter(|&i| i >= from_row_index).map(|i| i as i32)
    }

    /// The index of the row shown for the model at `path`: down the levels to the row, and from the
    /// row to its place.
    fn index_of_path(&self, path: &IndexPath) -> Option<usize> {
        let mut rows = self.roots();
        let last = path.count() - 1;
        for level in 0..=last {
            // While a level changes, what is shown is not yet what the level has. A listener that
            // asks then hears of the first row shown that has the path.
            if rows.is_changing() || self.ignore_collection_changes.get() {
                return self.flattened_rows.borrow().iter().position(|row| self.look_at(row).has_model_index_path(path));
            }
            let row = rows.row_of_model(path.get(level))?;
            if level == last {
                return self.index_of_row(&row);
            }
            rows = row.expanded_child_rows()?;
        }
        None
    }

    /// The place of `row` among the rows shown, if it is one of them.
    fn index_of_row(&self, row: &HierarchicalRow<M>) -> Option<usize> {
        let rows = self.flattened_rows.borrow();
        let find = |places: Range<usize>| {
            let index = places.start + rows[places.clone()].partition_point(|shown| self.look_at(shown).order() < row.order());
            rows[..places.end].get(index).filter(|shown| std::ptr::eq(Self::typed(shown), row)).map(|_| index)
        };
        let (start, count) = self.unnumbered.get();
        let end = start + count;
        if count == 0 {
            return find(0..rows.len());
        }
        // The number of the row says whether it is before the rows without a number, or after them.
        let number = |place: usize| rows.get(place).map(|shown| self.look_at(shown).order());
        let known = if start > 0 && number(start - 1) >= Some(row.order()) {
            find(0..start)
        } else if number(end).is_some_and(|first| first <= row.order()) {
            find(end..rows.len())
        } else {
            None
        };
        known.or_else(|| {
            self.number_rows();
            find(start..end)
        })
    }

    /// The row a search compares.
    #[inline]
    fn look_at<'a>(&self, row: &'a RowRef) -> &'a HierarchicalRow<M> {
        #[cfg(test)]
        self.rows_looked_at.set(self.rows_looked_at.get() + 1);
        Self::typed(row)
    }

    /// The numbers of the `count` rows at `index`: the one before the first of them, and how far apart they are, 0 where there are not enough between
    /// the row before them and the row after them.
    fn numbers_at(&self, index: usize, count: usize) -> (u64, u64) {
        let rows = self.flattened_rows.borrow();
        let before = index.checked_sub(1).map(|place| Self::typed(&rows[place]).order());
        let after = rows.get(index + count).map(|row| Self::typed(row).order());
        let parts = count as u64 + 1;
        let room = parts * ORDER_STEP;
        match (before, after) {
            (Some(before), Some(after)) => (before, (after - before) / parts),
            (Some(before), None) => (before, (u64::MAX - before).min(room) / parts),
            (None, Some(after)) => (after - after.min(room), after.min(room) / parts),
            (None, None) => (u64::MAX / 2, ORDER_STEP),
        }
    }

    /// Gives the rows without a number theirs; all rows get new ones where there are not enough.
    fn number_rows(&self) {
        let (index, count) = self.unnumbered.take();
        if count == 0 {
            return;
        }
        let (before, step) = self.numbers_at(index, count);
        let rows = self.flattened_rows.borrow();
        let (rows, before, step) = if step == 0 { (&rows[..], u64::MAX / 2, ORDER_STEP) } else { (&rows[index..index + count], before, step) };
        #[cfg(test)]
        self.rows_numbered.set(self.rows_numbered.get() + rows.len());
        for (place, row) in rows.iter().enumerate() {
            Self::typed(row).set_order(before + (place as u64 + 1) * step);
        }
    }

    /// Inserts `rows` at `index` of the rows shown.
    fn put_rows(&self, index: usize, rows: Vec<Rc<HierarchicalRow<M>>>) {
        self.number_rows();
        self.unnumbered.set((index, rows.len()));
        self.flattened_indents.borrow_mut().splice(index..index, rows.iter().map(|row| row.indent()));
        self.rows_mut().splice(index..index, rows.into_iter().map(|row| row as RowRef));
    }

    fn initialize_rows(&self) {
        let mut rows = Vec::new();
        Self::collect_child_rows(&self.roots(), &mut rows);
        self.put_rows(0, rows);
    }

    /// The rows `AddRowsAndDescendants` inserts for `row`: the row and the rows of its expanded
    /// descendants, depth first. The reference inserts them into the flattened list one by one; the
    /// port collects them and inserts them at once (`insert_rows`), which moves the rows after them
    /// once.
    fn collect_rows_and_descendants(row: Rc<HierarchicalRow<M>>, rows: &mut Vec<Rc<HierarchicalRow<M>>>) {
        let children = row.expanded_child_rows();
        rows.push(row);
        if let Some(children) = children {
            Self::collect_child_rows(&children, rows);
        }
    }

    /// The rows of `children` and of their expanded descendants, depth first.
    fn collect_child_rows(children: &RootRows<M>, rows: &mut Vec<Rc<HierarchicalRow<M>>>) {
        let children = children.to_vec();
        rows.reserve(children.len());
        for row in children {
            Self::collect_rows_and_descendants(row, rows);
        }
    }

    fn expand_collapse_recursive_core(rows: &[Rc<HierarchicalRow<M>>], predicate: &dyn Fn(&Rc<M>) -> bool) {
        for row in rows {
            if predicate(row.model()) {
                row.set_is_expanded(true);
                if let Some(children) = row.children() {
                    Self::expand_collapse_recursive_core(&children, predicate);
                }
            } else {
                if let Some(children) = row.children() {
                    Self::expand_collapse_recursive_core(&children, predicate);
                }
                row.set_is_expanded(false);
            }
        }
    }

    fn raise_reset(&self) {
        self.changed.raise(&RowsChangedArgs {
            action: NotifyCollectionChangedAction::Reset,
            new_items: &[],
            old_items: &[],
            new_starting_index: -1,
            old_starting_index: -1,
        });
    }

    fn add(&self, index: usize, items: Vec<Rc<HierarchicalRow<M>>>) {
        let mut rows = Vec::with_capacity(items.len());
        for row in items {
            Self::collect_rows_and_descendants(row, &mut rows);
        }
        self.insert_rows(index, rows);
    }

    /// Inserts `rows` at `index` of the flattened rows and raises the change.
    fn insert_rows(&self, index: usize, rows: Vec<Rc<HierarchicalRow<M>>>) {
        if rows.is_empty() {
            return;
        }
        let count = rows.len();
        self.put_rows(index, rows);
        if self.changed.has_handlers() {
            let snapshot = self.flattened_rows.borrow().clone();
            self.changed.raise(&RowsChangedArgs {
                action: NotifyCollectionChangedAction::Add,
                new_items: &snapshot[index..index + count],
                old_items: &[],
                new_starting_index: index as i32,
                old_starting_index: -1,
            });
        }
    }

    fn remove(&self, index: usize, count: usize) {
        if count == 0 {
            return;
        }
        // What is left of the rows without a number still follows each other.
        let (start, unnumbered) = self.unnumbered.get();
        let end = index + count;
        let taken = end.min(start + unnumbered).saturating_sub(index.max(start));
        self.unnumbered.set((start - (end.min(start) - index.min(start)), unnumbered - taken));
        self.flattened_indents.borrow_mut().drain(index..index + count);
        let old_items: Vec<RowRef> = self.rows_mut().drain(index..index + count).collect();
        if self.changed.has_handlers() {
            self.changed.raise(&RowsChangedArgs {
                action: NotifyCollectionChangedAction::Remove,
                new_items: &[],
                old_items: &old_items,
                new_starting_index: -1,
                old_starting_index: index as i32,
            });
        }
    }

    /// Where the rows go that are now at `index` among `siblings`, whose other rows are shown from
    /// `first`: before the sibling after them, or behind the one before them and what it shows.
    fn index_for(&self, siblings: &RootRows<M>, index: i32, count: usize, first: usize) -> usize {
        let index = index as usize;
        let place_of = |sibling: usize| siblings.try_get(sibling).and_then(|row| self.index_of_row(&row));
        place_of(index + count)
            .or_else(|| index.checked_sub(1).and_then(place_of).map(|place| self.end_of_row(place)))
            .unwrap_or(first)
    }

    /// The places of `rows`, which follow each other among their siblings, and of what they show.
    fn places_of(&self, rows: &[RowRef]) -> Range<usize> {
        let place_of = |row: Option<&RowRef>| self.index_of_row(Self::typed(row?));
        match (place_of(rows.first()), place_of(rows.last())) {
            (Some(first), Some(last)) => first..self.end_of_row(last),
            _ => 0..0,
        }
    }

    /// The place after the row at `place` and what it shows.
    fn end_of_row(&self, place: usize) -> usize {
        place + 1 + self.get_descendent_row_count(place as i32)
    }

    fn get_descendent_row_count(&self, row_index: i32) -> usize {
        let indents = self.flattened_indents.borrow();
        if row_index == -1 {
            return indents.len();
        }
        let depth = indents[row_index as usize];
        let mut i = row_index as usize + 1;
        while i < indents.len() && indents[i] > depth {
            i += 1;
        }
        i - (row_index as usize + 1)
    }

    fn typed_rows(items: &[RowRef]) -> Vec<Rc<HierarchicalRow<M>>> {
        items.iter().filter_map(as_hierarchical_row::<M>).collect()
    }

    /// The children of `parent`, or the roots, have changed.
    fn on_collection_changed(&self, parent: Option<&HierarchicalRow<M>>, e: &RowsChangedArgs<'_>) {
        if self.ignore_collection_changes.get() {
            return;
        }
        let parent_row_index = match parent.map(|parent| self.index_of_row(parent)) {
            None => -1,
            Some(Some(index)) => index as i32,
            Some(None) => return,
        };
        let first = (parent_row_index + 1) as usize;
        let siblings = match parent {
            None => Some(self.roots()),
            Some(parent) => parent.expanded_child_rows(),
        };
        let add = |items: &[RowRef]| {
            let index = siblings.as_ref().map_or(first, |rows| self.index_for(rows, e.new_starting_index, items.len(), first));
            self.add(index, Self::typed_rows(items));
        };
        let remove = |places: Range<usize>| self.remove(places.start, places.len());
        match e.action {
            NotifyCollectionChangedAction::Add => add(e.new_items),
            NotifyCollectionChangedAction::Remove => remove(self.places_of(e.old_items)),
            NotifyCollectionChangedAction::Replace | NotifyCollectionChangedAction::Move => {
                remove(self.places_of(e.old_items));
                add(e.new_items);
            }
            NotifyCollectionChangedAction::Reset => {
                self.remove(first, self.get_descendent_row_count(parent_row_index));
                if let Some(siblings) = &siblings {
                    let mut rows = Vec::new();
                    Self::collect_child_rows(siblings, &mut rows);
                    self.insert_rows(first, rows);
                }
            }
        }
    }
}

impl<M: TreeModel> IRows for HierarchicalRows<M> {
    fn count(&self) -> usize {
        self.flattened_rows.borrow().len()
    }

    fn get(&self, index: usize) -> RowRef {
        self.flattened_rows.borrow()[index].clone()
    }

    fn model_index_to_row_index(&self, model_index: &IndexPath) -> i32 {
        self.model_index_to_row_index_core(model_index)
    }

    fn row_index_to_model_index(&self, row_index: i32) -> IndexPath {
        let rows = self.flattened_rows.borrow();
        if row_index >= 0 && (row_index as usize) < rows.len() {
            Self::typed(&rows[row_index as usize]).model_index_path()
        } else {
            IndexPath::UNSELECTED
        }
    }

    fn add_collection_changed(&self, handler: Rc<RowsChangedHandler>) -> u64 {
        self.changed.add(handler)
    }

    fn remove_collection_changed(&self, token: u64) {
        self.changed.remove(token)
    }
}

impl<M: TreeModel> IExpanderRowController<M> for HierarchicalRows<M> {
    fn on_begin_expand_collapse(&self, row: &dyn IExpanderRow<M>) {
        if let Some(controller) = self.controller.upgrade() {
            controller.on_begin_expand_collapse(row);
        }
    }

    fn on_end_expand_collapse(&self, row: &dyn IExpanderRow<M>) {
        if let Some(controller) = self.controller.upgrade() {
            controller.on_end_expand_collapse(row);
        }
    }

    /// # Panics
    /// For a row that is not a [`HierarchicalRow`] (`NotSupportedException`).
    fn on_child_collection_changed(&self, row: &dyn IExpanderRow<M>, e: &RowsChangedArgs<'_>) {
        if self.ignore_collection_changes.get() {
            return;
        }
        match row.as_any().downcast_ref::<HierarchicalRow<M>>() {
            Some(row) => self.on_collection_changed(Some(row), e),
            None => panic!("Unexpected row type."),
        }
    }

    fn on_child_collection_replaced(&self, row: &dyn IExpanderRow<M>, children: Option<&Models<M>>) {
        if let Some(controller) = self.controller.upgrade() {
            if controller.replaces_child_collections() {
                controller.on_child_collection_replaced(row, children);
            }
        }
    }

    fn replaces_child_collections(&self) -> bool {
        true
    }
}
