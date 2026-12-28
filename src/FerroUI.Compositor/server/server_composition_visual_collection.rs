use super::{impl_animated_server_object, IAnimatedServerObject, IServerObject, ServerCompositionVisual, ServerCompositor, ServerObject};
use crate::generated::{
    ServerCompositionVisualCollectionHooks, ServerCompositionVisualCollectionProps,
};
use crate::platform::LtrbRect;
use crate::transport::BatchStreamReader;
use std::any::{Any, TypeId};
#[cfg(any(test, feature = "testing"))]
use std::cell::Cell;
use std::cell::RefCell;
use std::ops::Range;
use std::rc::{Rc, Weak};
use std::time::Duration;

/// From this many children a collection keeps a table of them.
const TABLE_FROM: usize = 32;

/// Number of children summarized per chunk in [`ChildrenTable`].
const CHUNK_SHIFT: usize = 6;
const CHUNK_SIZE: usize = 1 << CHUNK_SHIFT;

/// The bounds in the table of a child that has none: they meet nothing.
const NOWHERE: LtrbRect = LtrbRect::new(f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);

#[inline]
fn union_bounds(mut a: LtrbRect, b: LtrbRect) -> LtrbRect {
    a.left = a.left.min(b.left);
    a.top = a.top.min(b.top);
    a.right = a.right.max(b.right);
    a.bottom = a.bottom.max(b.bottom);
    a
}

#[inline]
fn intersects_any(bounds: LtrbRect, clips: &[LtrbRect], origin: LtrbRect) -> bool {
    if origin.intersects(bounds) {
        return true;
    }
    for clip in clips {
        if clip.intersects(bounds) {
            return true;
        }
    }
    false
}

#[cfg(any(test, feature = "testing"))]
crate::ferro_thread_local! {
    /// Whether no collection keeps a table: the walks visit every child, as upstream does.
    static WITHOUT_TABLES: Cell<bool> = const { Cell::new(false) };
    /// How many children the update pass and the render walk left out by a table.
    static LEFT_OUT: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
}

/// Makes the collections that read their children from now on keep no table (or keep one again).
#[cfg(any(test, feature = "testing"))]
pub fn set_without_children_tables(value: bool) {
    WITHOUT_TABLES.with(|without| without.set(value));
}

/// How many children the update pass and the render walk left out by a table since the last call.
#[cfg(any(test, feature = "testing"))]
pub fn take_children_left_out() -> (usize, usize) {
    LEFT_OUT.with(|left_out| left_out.replace((0, 0)))
}

/// What a collection of many children keeps of each of them beside the visual, in the order of the
/// children, for the walks of the tree to leave children out without a look at the visual (not from
/// upstream; docs/porting/desktop-performance.md, section 9.48). A walk that visits every child of a
/// container of tens of thousands reads every one of them in each frame, for the few that changed
/// or that are in the dirty region.
#[derive(Default)]
struct ChildrenTable {
    /// Where each child is in the space of the holder (its `transformed_sub_tree_bounds`); `NOWHERE`
    /// for a child without bounds.
    bounds: Vec<LtrbRect>,
    /// Union of `bounds` for each 64-child chunk, letting `bounds_of_children` and
    /// `next_child_in_rects` skip clean regions 64 children at a time from L1 cache.
    chunk_bounds: Vec<LtrbRect>,
    /// Whether the corresponding entry of `chunk_bounds` needs recomputation from `bounds`.
    chunk_bounds_dirty: Vec<bool>,
    /// Fast path flag: true when any entry in `chunk_bounds_dirty` is set.
    any_chunk_bounds_dirty: bool,
    /// Whether the update pass has something to do in the child or below it.
    dirty: Vec<bool>,
    /// Bitset mirroring `dirty` (64 children per `u64`) for O(N/64) dirty scans.
    dirty_bits: Vec<u64>,
    /// Whether the table is that of the children. One that a child wrote to which is not where it
    /// says in the list is not, until the list is read again; neither is that of a few children.
    current: bool,
}

impl ChildrenTable {
    fn ensure_chunk_bounds(&mut self) {
        if !self.any_chunk_bounds_dirty {
            return;
        }
        let len = self.bounds.len();
        for (chunk, is_dirty) in self.chunk_bounds_dirty.iter_mut().enumerate() {
            if !*is_dirty {
                continue;
            }
            let start = chunk << CHUNK_SHIFT;
            let end = (start + CHUNK_SIZE).min(len);
            let mut all = NOWHERE;
            for b in &self.bounds[start..end] {
                all = union_bounds(all, *b);
            }
            self.chunk_bounds[chunk] = all;
            *is_dirty = false;
        }
        self.any_chunk_bounds_dirty = false;
    }
}

/// Server-side counterpart of the children collection of a visual.
pub struct ServerCompositionVisualCollection {
    object: ServerObject,
    props: ServerCompositionVisualCollectionProps,
    /// The items as visuals: what the tree walks iterate.
    typed: RefCell<Rc<Vec<Rc<ServerCompositionVisual>>>>,
    table: RefCell<ChildrenTable>,
    /// The pairs of child visuals, by their numbers in `typed`, that are painted in the other order than in the last frame, those of one after each other.
    passed: RefCell<Vec<(u32, u32)>>,
}

impl ServerCompositionVisualCollection {
    pub fn new(compositor: &Rc<ServerCompositor>) -> Rc<ServerCompositionVisualCollection> {
        Rc::new_cyclic(|this: &Weak<ServerCompositionVisualCollection>| {
            let owner: Weak<dyn IAnimatedServerObject> = this.clone();
            ServerCompositionVisualCollection {
                object: ServerObject::new(compositor, owner),
                props: ServerCompositionVisualCollectionProps::new(),
                typed: RefCell::new(Rc::new(Vec::new())),
                table: RefCell::new(ChildrenTable::default()),
                passed: RefCell::new(Vec::new()),
            }
        })
    }

    /// Notes the children that passed each other in the list that was just read, for the update pass.
    pub(super) fn note_passed(&self, pairs: Vec<(u32, u32)>) {
        self.passed.replace(pairs);
    }

    pub(super) fn take_passed(&self) -> Vec<(u32, u32)> {
        std::mem::take(&mut *self.passed.borrow_mut())
    }

    /// A snapshot of the items.
    pub fn list(&self) -> Rc<Vec<Rc<ServerCompositionVisual>>> {
        self.typed.borrow().clone()
    }

    pub fn count(&self) -> usize {
        self.typed.borrow().len()
    }

    /// Makes the table of the children that were read, when they are many.
    fn read_table(&self) {
        let children = self.typed.borrow();
        let mut table = self.table.borrow_mut();
        table.bounds.clear();
        table.chunk_bounds.clear();
        table.chunk_bounds_dirty.clear();
        table.any_chunk_bounds_dirty = false;
        table.dirty.clear();
        table.dirty_bits.clear();
        #[cfg(any(test, feature = "testing"))]
        let keeps = !WITHOUT_TABLES.with(|without| without.get());
        #[cfg(not(any(test, feature = "testing")))]
        let keeps = true;
        table.current = keeps && children.len() >= TABLE_FROM;
        if !table.current {
            table.bounds.shrink_to_fit();
            table.chunk_bounds.shrink_to_fit();
            table.chunk_bounds_dirty.shrink_to_fit();
            table.dirty.shrink_to_fit();
            table.dirty_bits.shrink_to_fit();
            return;
        }
        let chunks = children.len().div_ceil(CHUNK_SIZE);
        table.bounds.reserve_exact(children.len());
        table.chunk_bounds.resize(chunks, NOWHERE);
        table.chunk_bounds_dirty.resize(chunks, false);
        table.dirty.reserve_exact(children.len());
        table.dirty_bits.resize(chunks, 0);
        for (index, child) in children.iter().enumerate() {
            child.set_index_in_parent(index);
            let b = child.transformed_sub_tree_bounds().unwrap_or(NOWHERE);
            let d = child.update_pass_comes_here();
            let chunk = index >> CHUNK_SHIFT;
            table.bounds.push(b);
            table.chunk_bounds[chunk] = union_bounds(table.chunk_bounds[chunk], b);
            table.dirty.push(d);
            if d {
                table.dirty_bits[chunk] |= 1u64 << (index & (CHUNK_SIZE - 1));
            }
        }
    }

    /// There are `count` other children in place of those that were at `range`: the table has their rows, and those after them know where they are.
    fn change_table(&self, range: Range<usize>, count: usize) {
        let children = self.typed.borrow();
        let mut table = self.table.borrow_mut();
        if !table.current || children.len() < TABLE_FROM {
            drop((children, table));
            return self.read_table();
        }
        let new = &children[range.start..range.start + count];
        let ends = if count == range.len() { range.end } else { children.len() };
        for (index, child) in children.iter().enumerate().take(ends).skip(range.start) {
            child.set_index_in_parent(index);
        }
        let first = range.start >> CHUNK_SHIFT;
        table.bounds.splice(range.clone(), new.iter().map(|child| child.transformed_sub_tree_bounds().unwrap_or(NOWHERE)));
        table.dirty.splice(range, new.iter().map(|child| child.update_pass_comes_here()));
        // The chunks that have other children than before.
        let table = &mut *table;
        let chunks = children.len().div_ceil(CHUNK_SIZE);
        table.chunk_bounds.resize(chunks, NOWHERE);
        table.chunk_bounds_dirty.resize(chunks, false);
        table.dirty_bits.resize(chunks, 0);
        for chunk in first..ends.div_ceil(CHUNK_SIZE) {
            table.chunk_bounds_dirty[chunk] = true;
            table.any_chunk_bounds_dirty = true;
            let start = chunk << CHUNK_SHIFT;
            let dirty = &table.dirty[start..(start + CHUNK_SIZE).min(children.len())];
            table.dirty_bits[chunk] = dirty.iter().enumerate().fold(0, |bits, (at, dirty)| bits | u64::from(*dirty) << at);
        }
    }

    /// Writes the row of `child` in the table. Nothing is written without a table, and a child
    /// that is not where it says ends the table.
    fn with_row(&self, child: &ServerCompositionVisual, write: impl FnOnce(&mut ChildrenTable, usize)) {
        let mut table = self.table.borrow_mut();
        if !table.current {
            return;
        }
        let index = child.index_in_parent();
        if self.typed.borrow().get(index).is_some_and(|at| std::ptr::eq(Rc::as_ptr(at), child)) {
            write(&mut table, index);
        } else {
            table.current = false;
        }
    }

    /// The update pass has something to do in `child` or below it.
    pub(super) fn child_is_dirty(&self, child: &ServerCompositionVisual) {
        self.with_row(child, |table, index| {
            table.dirty[index] = true;
            table.dirty_bits[index >> CHUNK_SHIFT] |= 1u64 << (index & (CHUNK_SIZE - 1));
        });
    }

    /// The update pass was at `child`: it has nothing left to do there, and `bounds` are those it
    /// computed for the child, when it did.
    pub(super) fn child_is_updated(&self, child: &ServerCompositionVisual, bounds: Option<Option<LtrbRect>>) {
        self.with_row(child, |table, index| {
            table.dirty[index] = false;
            table.dirty_bits[index >> CHUNK_SHIFT] &= !(1u64 << (index & (CHUNK_SIZE - 1)));
            if let Some(bounds) = bounds {
                let next = bounds.unwrap_or(NOWHERE);
                if table.bounds[index] != next {
                    table.bounds[index] = next;
                    let chunk = index >> CHUNK_SHIFT;
                    table.chunk_bounds_dirty[chunk] = true;
                    table.any_chunk_bounds_dirty = true;
                }
            }
        });
    }

    /// The first child at or after `from` that the update pass has something to do in or below:
    /// `from` without a table, the number of children when there is none.
    pub(super) fn next_dirty_child(&self, from: usize) -> usize {
        let table = self.table.borrow();
        if !table.current {
            return from;
        }
        let len = table.dirty.len();
        if from >= len {
            return len;
        }
        let mut chunk = from >> CHUNK_SHIFT;
        let first_word = table.dirty_bits[chunk] & (!0u64 << (from & (CHUNK_SIZE - 1)));
        let next = if first_word != 0 {
            ((chunk << CHUNK_SHIFT) + first_word.trailing_zeros() as usize).min(len)
        } else {
            chunk += 1;
            let mut found = len;
            while chunk < table.dirty_bits.len() {
                let word = table.dirty_bits[chunk];
                if word != 0 {
                    found = ((chunk << CHUNK_SHIFT) + word.trailing_zeros() as usize).min(len);
                    break;
                }
                chunk += 1;
            }
            found
        };
        debug_assert!(
            self.typed.borrow()[from..next].iter().all(|child| !child.update_pass_comes_here()),
            "a child the update pass has to come to is not marked in the table of the children"
        );
        #[cfg(any(test, feature = "testing"))]
        LEFT_OUT.with(|left_out| left_out.set((left_out.get().0 + next - from, left_out.get().1)));
        next
    }

    /// The bounds of all children united, in the space of the holder: what the update pass unites
    /// child by child when it visits every one. `None` for a few children, which have no table and
    /// are all visited.
    pub(super) fn bounds_of_children(&self) -> Option<Option<LtrbRect>> {
        let mut table = self.table.borrow_mut();
        if !table.current {
            // A table that ended while the pass was in the children (none does, as the tree is
            // sent) may have left children out: the visuals have what the table had.
            drop(table);
            let children = self.typed.borrow();
            return (children.len() >= TABLE_FROM).then(|| {
                children.iter().fold(None, |all, child| LtrbRect::full_union(all, child.transformed_sub_tree_bounds()))
            });
        }
        table.ensure_chunk_bounds();
        // A chunk that is nowhere changes nothing.
        let mut all = NOWHERE;
        for bounds in &table.chunk_bounds {
            all = union_bounds(all, *bounds);
        }
        Some((all != NOWHERE).then_some(all))
    }

    /// Whether the collection has a table of its children.
    #[inline]
    pub(super) fn has_table(&self) -> bool {
        self.table.borrow().current
    }

    /// The first child at or after `from` whose bounds meet any rectangle in `clips` or `origin`
    /// (all in the space of the holder): `from` without a table, the number of children when there
    /// is none.
    pub(super) fn next_child_in_rects(&self, from: usize, clips: &[LtrbRect], origin: LtrbRect) -> usize {
        self.next_child_that(from, |bounds| intersects_any(bounds, clips, origin))
    }

    /// The first child at or after `from` that `meets` says yes of: it is asked for the bounds of a
    /// child in the space of the holder, and for those around several children.
    pub(super) fn next_child_that(&self, from: usize, meets: impl Fn(LtrbRect) -> bool) -> usize {
        if self.table.borrow().any_chunk_bounds_dirty {
            self.table.borrow_mut().ensure_chunk_bounds();
        }
        let table = self.table.borrow();
        if !table.current {
            return from;
        }
        let len = table.bounds.len();
        if from >= len {
            return len;
        }
        let mut i = from;
        let mut next = len;
        while i < len {
            let chunk = i >> CHUNK_SHIFT;
            let chunk_end = ((chunk + 1) << CHUNK_SHIFT).min(len);
            if !meets(table.chunk_bounds[chunk]) {
                i = chunk_end;
                continue;
            }
            for idx in i..chunk_end {
                if meets(table.bounds[idx]) {
                    next = idx;
                    i = len;
                    break;
                }
            }
            if next == len {
                i = chunk_end;
            }
        }
        #[cfg(any(test, feature = "testing"))]
        LEFT_OUT.with(|left_out| left_out.set((left_out.get().0, left_out.get().1 + next - from)));
        next
    }

    /// The first child at or after `from` whose bounds meet `clip` or `origin` (both in the space
    /// of the holder): `from` without a table, the number of children when there is none.
    #[allow(dead_code)]
    pub(super) fn next_child_in(&self, from: usize, clip: LtrbRect, origin: LtrbRect) -> usize {
        self.next_child_in_rects(from, &[clip], origin)
    }
}

impl ServerCompositionVisualCollectionHooks for ServerCompositionVisualCollection {}

impl_animated_server_object!(ServerCompositionVisualCollection, object);

impl IServerObject for ServerCompositionVisualCollection {
    fn deserialize_changes_core(&self, reader: &mut BatchStreamReader<'_>, committed_at: Duration) {
        let Some((range, count)) = self.props.deserialize_changes_core(self, reader, committed_at) else { return };
        // No update pass came here since children passed others in the list before (a second batch of the frame, a holder that is not visible): the numbers are of
        // that list, and each of these children is drawn again itself.
        for pairs in self.take_passed().chunk_by(|a, b| a.0 == b.0) {
            let child = self.typed.borrow()[pairs[0].0 as usize].clone();
            child.order_changed();
        }
        let new = self.props.list().items_of::<ServerCompositionVisual>(range.start..range.start + count);
        let before: Vec<_> = Rc::make_mut(&mut *self.typed.borrow_mut()).splice(range.clone(), new).collect();
        self.change_table(range.clone(), count);
        if let Some(compositor) = self.object.compositor() {
            compositor.orders.children_changed(range.start, before, count, self.list());
        }
    }

    fn dispose(&self) {
        self.props.list().clear();
        *self.typed.borrow_mut() = Rc::new(Vec::new());
        self.take_passed();
        self.read_table();
    }

    fn get_props(&self, type_id: TypeId) -> Option<&dyn Any> {
        self.props.find_props(type_id)
    }

    fn as_animated(self: Rc<Self>) -> Option<Rc<dyn IAnimatedServerObject>> {
        Some(self)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn into_any_rc(self: Rc<Self>) -> Rc<dyn Any> {
        self
    }
}
