//! The drawing of a visual that has no composition visual, in the composition visual of the
//! nearest visual above it that has one: a drawing item
//! (docs/porting/desktop-performance.md, section 9.42).
//!
//! A visual that draws, and needs nothing else of a composition visual, does not get one: what
//! it drew, where it is in the composition visual above and its size when it clips to it are
//! an item of that visual, the holder. The items and the child visuals of a holder are painted
//! in one order, that of the visual tree below it.
//!
//! The clip of an item cuts what is under its visual too, where that is items: they follow the
//! item in the list, and it has their number (section 9.115). A visual that clips others and
//! draws nothing itself has an item without a drawing.
//!
//! Deviation (DEVIATIONS.md, Composition visuals): upstream creates a composition visual for
//! every visual.

use super::drawing::CompositionRenderData;
use super::item_blocks::{ItemBlocks, MetBlocks, BLOCK};
use super::item_scopes::{place_scopes, ItemClip, ScopedItem, NO_SCOPE};
use super::server::{
    DRAW_ITEM_BELOW, DRAW_ITEM_CLIP, DRAW_ITEM_CONTENT, DRAW_ITEM_OFFSET, DRAW_ITEM_REDRAWN, DRAW_ITEM_VISIBLE,
};
use super::transport::{BatchStreamWriter, IRegisterForSerialization};
use super::CompositionVisual;
use crate::platform::LtrbRect;
use crate::utilities::OptionCell;
use crate::{CornerRadius, Ref, Visual, WeakRef};
use smallvec::SmallVec;
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::{Rc, Weak};

/// What the server is told of an item: one of the `DRAW_ITEM_*` bits each.
const CHANGES: u8 =
    DRAW_ITEM_CONTENT | DRAW_ITEM_REDRAWN | DRAW_ITEM_OFFSET | DRAW_ITEM_CLIP | DRAW_ITEM_VISIBLE | DRAW_ITEM_BELOW;
/// The item is in the list of its holder and the server was not told of it yet, or was told of
/// it as an item of another holder: it is written whole.
const FRESH: u8 = 0x40;
/// The item is counted among the updates that are being written.
const COLLECTED: u8 = 0x80;

/// The item is in no list.
const NO_INDEX: u32 = u32::MAX;

/// The visual left its visual tree and the item is kept for its return (section 9.32).
const DEPARTED: u8 = 1;
/// The item's visual is not effectively visible.
const HIDDEN: u8 = 4;

/// The clip of an item, and how many of the items after it are cut by it as well.
struct HeldClip {
    clip: Cell<ItemClip>,
    below: Cell<u32>,
}

/// What a visual without a composition visual drew, as the composition visual above shows it.
pub(crate) struct CompositionDrawItem {
    element: WeakRef<Visual>,
    data: OptionCell<Rc<CompositionRenderData>>,
    /// Where the visual is in the nearest one around it whose clip cuts the item, the one of the item `scope`, or in
    /// the holder: one that moves with what is in its clip changes its own place alone (section 9.130).
    offset: Cell<(f64, f64)>,
    /// The clip of a visual that clips to its bounds.
    clip: OptionCell<Box<HeldClip>>,
    /// The composition visual whose list the item is in.
    holder: OptionCell<Weak<CompositionVisual>>,
    /// Where the item is in the list of its holder.
    index: Cell<u32>,
    /// How many items before this one the nearest one is whose clip cuts it, 0 for none: a clip cuts 32 items at most.
    scope: Cell<u8>,
    /// What changed since the server was told: `DRAW_ITEM_*`, `FRESH` and `COLLECTED`.
    pending: Cell<u8>,
    flags: Cell<u8>,
}

impl CompositionDrawItem {
    pub(crate) fn new(
        element: &Visual,
        data: Option<Rc<CompositionRenderData>>,
        offset: (f64, f64),
        clip: Option<ItemClip>,
    ) -> Rc<CompositionDrawItem> {
        let item = CompositionDrawItem {
            element: element.to_ref().downgrade(),
            data: OptionCell::new(),
            offset: Cell::new(offset),
            clip: OptionCell::new(),
            holder: OptionCell::new(),
            index: Cell::new(NO_INDEX),
            scope: Cell::new(0),
            pending: Cell::new(0),
            flags: Cell::new(0),
        };
        item.data.set(data);
        item.clip.set(clip.map(HeldClip::boxed));
        Rc::new(item)
    }

    /// The visual that drew the item, if it is alive.
    pub(crate) fn element(&self) -> Option<Ref<Visual>> {
        self.element.upgrade()
    }

    pub(crate) fn data(&self) -> Option<Rc<CompositionRenderData>> {
        self.data.get()
    }

    /// Whether the visual drew something: an item without a drawing is there for its clip.
    #[inline]
    pub(crate) fn has_data(&self) -> bool {
        self.data.is_some()
    }

    /// Where the item is in the clip around it, or in the holder.
    #[cfg(test)]
    pub(crate) fn offset(&self) -> (f64, f64) {
        self.offset.get()
    }

    /// Where the item is in the holder.
    pub(crate) fn position(&self) -> (f64, f64) {
        if self.scope.get() == 0 {
            return self.offset.get();
        }
        let position = self.holder().and_then(|holder| Some(self.position_in(&holder.draw_items()?.items.borrow())));
        position.unwrap_or(self.offset.get())
    }

    /// Where the item is in the holder, whose list is `items`.
    fn position_in(&self, items: &[Rc<CompositionDrawItem>]) -> (f64, f64) {
        let (x, y) = self.offset.get();
        match items.get(self.scope() as usize) {
            Some(around) => {
                let (left, top) = around.position_in(items);
                (left + x, top + y)
            }
            None => (x, y),
        }
    }

    /// Where the item is in the holder, when the clip around it is at `origin` there.
    fn offset_from(&self, origin: (f64, f64)) -> (f64, f64) {
        let (x, y) = self.offset.get();
        (origin.0 + x, origin.1 + y)
    }

    /// Whether the clip of the item cuts others, which are placed in it.
    #[inline]
    pub(crate) fn holds_others(&self) -> bool {
        self.below() != 0
    }

    /// The size the visual clips to.
    pub(crate) fn clip(&self) -> Option<(f64, f64)> {
        self.item_clip().map(|clip| clip.size)
    }

    fn item_clip(&self) -> Option<ItemClip> {
        self.clip.with(|held| held.map(|held| held.clip.get()))
    }

    /// Where the item is in the list of its holder.
    pub(crate) fn index(&self) -> u32 {
        self.index.get()
    }

    /// Whether the visual left its tree and the item is kept for its return: it is neither
    /// drawn nor hit until then.
    pub(crate) fn is_departed(&self) -> bool {
        self.flags.get() & DEPARTED != 0
    }

    pub(crate) fn set_departed(&self, departed: bool) {
        let flags = self.flags.get();
        self.flags.set(if departed { flags | DEPARTED } else { flags & !DEPARTED });
    }

    /// Whether the item is in the list of `holder`.
    pub(crate) fn is_held_by(&self, holder: &CompositionVisual) -> bool {
        self.holder.with(|held| held.is_some_and(|held| std::ptr::eq(held.as_ptr(), holder)))
    }

    /// The composition visual that shows the item, if it is in the list of one.
    pub(crate) fn holder(&self) -> Option<Rc<CompositionVisual>> {
        self.holder.with(|held| held.and_then(Weak::upgrade))
    }

    /// Whether the item's visual is effectively visible.
    pub(crate) fn is_visible(&self) -> bool {
        self.flags.get() & HIDDEN == 0
    }

    /// Whether a hit test finds the item where it draws: a hidden one is left out, as a hidden composition visual is, also when no filter asks.
    #[inline]
    pub(crate) fn can_be_hit(&self) -> bool {
        self.flags.get() & (DEPARTED | HIDDEN) == 0 && self.has_data()
    }

    /// Updates effective visibility without rebuilding the holder's draw-item list.
    pub(crate) fn set_visible(self: &Rc<Self>, visible: bool) {
        if self.is_visible() != visible {
            let flags = self.flags.get();
            self.flags.set(if visible { flags & !HIDDEN } else { flags | HIDDEN });
            self.mark(DRAW_ITEM_VISIBLE);
        }
    }

    /// A rectangle of the holder that what the item draws is inside: its clip, or the bounds
    /// of its drawing. `None` when it draws nothing.
    fn hit_bounds(&self, items: &[Rc<CompositionDrawItem>]) -> Option<LtrbRect> {
        if !self.is_visible() {
            return None;
        }
        let (x, y) = self.position_in(items);
        if let Some(clip) = self.item_clip() {
            return self.has_data().then(|| clip.rect((x, y)));
        }
        let bounds = self.data.get()?.bounds()?;
        Some(LtrbRect::new(bounds.left + x, bounds.top + y, bounds.right + x, bounds.bottom + y))
    }

    /// Another drawing: the one the item had is disposed.
    pub(crate) fn set_data(self: &Rc<Self>, data: Rc<CompositionRenderData>) {
        if let Some(old) = self.data.replace(Some(data)) {
            old.dispose();
        }
        self.mark(DRAW_ITEM_CONTENT);
    }

    /// The same drawing, recorded again: something it draws through may have changed
    /// (section 9.14).
    pub(crate) fn mark_redrawn(self: &Rc<Self>) {
        self.mark(DRAW_ITEM_REDRAWN);
    }

    pub(crate) fn set_offset(self: &Rc<Self>, offset: (f64, f64)) {
        if self.offset.get() != offset {
            self.offset.set(offset);
            self.mark(DRAW_ITEM_OFFSET);
        }
    }

    /// Another clip, which cuts the items the one before cut.
    pub(crate) fn set_clip(self: &Rc<Self>, clip: Option<ItemClip>) {
        if self.item_clip() == clip {
            return;
        }
        match clip {
            Some(clip) if self.clip.is_some() => {
                self.clip.with(|held| held.into_iter().for_each(|held| held.clip.set(clip)));
            }
            Some(clip) => self.clip.set(Some(HeldClip::boxed(clip))),
            None => {
                self.set_below(0);
                self.clip.set(None);
            }
        }
        self.mark(DRAW_ITEM_CLIP);
    }

    /// How many of the items after this one its clip cuts: those of the visuals under its own.
    pub(crate) fn set_below(self: &Rc<Self>, below: u32) {
        if self.below() == below {
            return;
        }
        debug_assert!(self.clip.is_some(), "only a clip cuts what is below");
        self.clip.with(|held| held.into_iter().for_each(|held| held.below.set(below)));
        self.mark(DRAW_ITEM_BELOW);
    }

    /// Takes the drawing out of the item, for the composition visual its visual gets.
    pub(crate) fn take_data(&self) -> Option<Rc<CompositionRenderData>> {
        self.data.take()
    }

    /// The end of the item: its visual draws nothing, or is gone. The holder is built again by
    /// the caller.
    pub(crate) fn release(&self) {
        if let Some(data) = self.data.take() {
            data.dispose();
        }
        self.set_departed(false);
    }

    fn mark(self: &Rc<Self>, bits: u8) {
        let pending = self.pending.get();
        self.pending.set(pending | bits);
        let Some(holder) = self.holder() else { return };
        let Some(list) = holder.draw_items() else { return };
        // It may be hit elsewhere, and what is in its clip with it.
        match self.below() as usize {
            0 => list.invalidate_hit_bounds(self.index.get()),
            below => list.invalidate_hit_bounds_of(self.index.get() as usize, self.index.get() as usize + 1 + below),
        }
        if bits & DRAW_ITEM_BELOW != 0 {
            list.scopes_changed.set(true);
        }
        // With something pending it is already among the updates of its holder, or written
        // whole with its list.
        if pending == 0 {
            list.updated.borrow_mut().push(self.clone());
            holder.register_for_serialization();
        }
    }

    fn write_clip(&self, writer: &mut BatchStreamWriter<'_>) {
        match self.item_clip() {
            Some(ItemClip { size: (width, height), corners }) => {
                let is_rounded = corners != CornerRadius::default();
                writer.write(if is_rounded { 2u8 } else { 1u8 });
                writer.write(width);
                writer.write(height);
                if is_rounded {
                    writer.write(corners);
                }
            }
            None => writer.write(0u8),
        }
    }

    fn write_full(&self, writer: &mut BatchStreamWriter<'_>) {
        writer.write_server_object(self.data.get().map(|data| data.server()));
        let (x, y) = self.offset.get();
        writer.write(x);
        writer.write(y);
        self.write_clip(writer);
        // 0 where the item is not visible, 1 where it is, 2 where it is and its drawing is drawn again.
        let is_redrawn = self.pending.get() & DRAW_ITEM_REDRAWN != 0;
        writer.write(match (self.is_visible(), is_redrawn) {
            (false, _) => 0u8,
            (true, false) => 1,
            (true, true) => 2,
        });
        writer.write(self.below());
    }
}

impl HeldClip {
    fn boxed(clip: ItemClip) -> Box<HeldClip> {
        Box::new(HeldClip { clip: Cell::new(clip), below: Cell::new(0) })
    }
}

impl ScopedItem for CompositionDrawItem {
    fn below(&self) -> u32 {
        self.clip.with(|held| held.map_or(0, |held| held.below.get()))
    }

    fn scope(&self) -> u32 {
        match self.scope.get() {
            0 => NO_SCOPE,
            back => self.index.get() - u32::from(back),
        }
    }
}

impl Drop for CompositionDrawItem {
    fn drop(&mut self) {
        // One that nothing released: its visual and its holder are gone.
        if let Some(data) = self.data.take() {
            data.dispose();
        }
    }
}

/// What is below a composition visual in paint order: the composition visuals of the nearest
/// visuals that have one, and the items of the visuals between that draw without one.
pub(crate) enum CompositionEntry {
    Visual(Ref<Visual>),
    Item(Ref<Visual>, Rc<CompositionDrawItem>),
}

/// Items that take the place of a range of a list.
pub(crate) struct ReplacedItems {
    pub(crate) range: Range<usize>,
    pub(crate) items: Vec<Rc<CompositionDrawItem>>,
    /// How many child visuals are painted before `items`.
    pub(crate) children_before: usize,
}

impl ReplacedItems {
    /// Leaves out what `current`, the list of `holder`, has at the same place, at both ends. Whether anything is left.
    fn leave_out_what_stays(&mut self, current: &[Rc<CompositionDrawItem>], holder: &CompositionVisual) -> bool {
        let stays = |(old, new): &(&Rc<CompositionDrawItem>, &Rc<CompositionDrawItem>)| {
            Rc::ptr_eq(old, new) && new.is_held_by(holder)
        };
        let old = &current[self.range.clone()];
        let first = old.iter().zip(&self.items).take_while(stays).count();
        let rest = old.len().min(self.items.len()) - first;
        let last = old.iter().rev().zip(self.items.iter().rev()).take(rest).take_while(stays).count();
        self.items.truncate(self.items.len() - last);
        self.items.drain(..first);
        self.range = self.range.start + first..self.range.end - last;
        !self.range.is_empty() || !self.items.is_empty()
    }
}

/// What is another one below the visual whose composition visual has a list than when the list was made, where that is known (section
/// 9.134): the rest of the list stays.
#[derive(Default)]
pub(crate) struct NotedChanges {
    /// The visual children that came, or have something else to show, themselves or below them; each with about where it is among the children.
    pub(crate) children: Vec<(WeakRef<Visual>, usize)>,
    /// The items whose visuals left, and where they are in the list.
    pub(crate) left: Vec<(Rc<CompositionDrawItem>, usize)>,
}

/// Where the list of the server and the one here differ: they have the same `first` items at the start and the same `last` items at the end.
#[derive(Clone, Copy)]
struct Replaced {
    first: usize,
    last: usize,
    /// How many items the list of the server has.
    sent: usize,
}

impl Replaced {
    /// A list with as many items now, after a change that kept `first` items at its start and `last` ones at its end.
    fn and(self, first: usize, last: usize, count: usize) -> Replaced {
        let first = self.first.min(first);
        // An item is counted at one end only.
        let last = self.last.min(last).min(self.sent.min(count) - first);
        Replaced { first, last, sent: self.sent }
    }
}

/// The items of a composition visual, and what the server was not told of them yet.
#[derive(Default)]
pub(crate) struct DrawItemList {
    items: RefCell<Vec<Rc<CompositionDrawItem>>>,
    /// For each child visual, the number of items painted before it. A child without an entry
    /// is painted after every item.
    child_positions: RefCell<Vec<u32>>,
    /// What of the list the server has is another one in `items`.
    replaced: Cell<Option<Replaced>>,
    positions_changed: Cell<bool>,
    /// An item cuts another number of the items after it than when the scopes were placed.
    scopes_changed: Cell<bool>,
    /// What of the list is to be made anew, where that is not all of it.
    noted: OptionCell<Box<NotedChanges>>,
    /// The items the server has that changed.
    updated: RefCell<Vec<Rc<CompositionDrawItem>>>,
    /// Where the items draw, once a hit test asked for it: a list of fewer than [`BLOCK`] items
    /// has none.
    hit_bounds: OptionCell<Box<ItemBlocks>>,
}

/// A hit test on its way over the items of a list, from the last to the first.
pub(crate) struct HitPass {
    /// The items from this one on were passed.
    end: usize,
    met: MetBlocks,
    /// What the clips around the last item said: most items share them with their neighbours.
    around: Option<ClipsAround>,
}

impl HitPass {
    pub(crate) fn before(end: usize) -> HitPass {
        HitPass { end, met: MetBlocks::default(), around: None }
    }

    /// Something else may have run since the last item: what the clips around it said is asked for again.
    pub(crate) fn forget_clips(&mut self) {
        self.around = None;
    }
}

/// The clips that cut an item.
#[derive(Clone, Copy, Default)]
struct ClipsAround {
    /// The nearest of them.
    scope: u32,
    /// Where it is in the holder.
    origin: (f64, f64),
    /// The outermost of them that is missed.
    missed: Option<u32>,
}

impl ClipsAround {
    fn of(items: &[Rc<CompositionDrawItem>], scope: u32, meets: &dyn Fn(LtrbRect) -> bool) -> ClipsAround {
        let Some(item) = items.get(scope as usize) else {
            return ClipsAround { scope, origin: (0.0, 0.0), missed: None };
        };
        let around = ClipsAround::of(items, item.scope(), meets);
        let origin = item.offset_from(around.origin);
        let is_missed = || item.item_clip().is_some_and(|clip| !meets(clip.rect(origin)));
        ClipsAround { scope, origin, missed: around.missed.or_else(|| is_missed().then_some(scope)) }
    }
}

impl DrawItemList {
    pub(super) fn has_changes(&self) -> bool {
        self.replaced.get().is_some() || self.positions_changed.get() || !self.updated.borrow().is_empty()
    }

    pub(crate) fn count(&self) -> usize {
        self.items.borrow().len()
    }

    pub(crate) fn item_at(&self, index: usize) -> Option<Rc<CompositionDrawItem>> {
        self.items.borrow().get(index).cloned()
    }

    /// The last of the items `start..end` of the pass that may be hit, and where it is in the
    /// holder; the pass goes on before it. `meets` says whether a rectangle of the holder is hit.
    ///
    /// The items of a block whose bounds are missed are passed over together, and so is an item
    /// whose clip is missed with those it cuts, which follow it: the pass comes to them first,
    /// and goes on before the clip (section 9.133).
    pub(crate) fn last_that_may_be_hit(
        &self,
        start: usize,
        pass: &mut HitPass,
        meets: &dyn Fn(LtrbRect) -> bool,
    ) -> Option<(Rc<CompositionDrawItem>, (f64, f64))> {
        let items = self.items.borrow();
        let mut blocks = (items.len() >= BLOCK).then(|| {
            self.hit_bounds.take().unwrap_or_else(|| {
                let mut blocks = Box::<ItemBlocks>::default();
                blocks.replace_from(0, items.len());
                blocks
            })
        });
        // Whatever changes the length of the list tells the blocks (`invalidate_hit_bounds_from`).
        debug_assert!(blocks.as_ref().is_none_or(|blocks| blocks.are_of(items.len())));
        let bounds_of = |index: usize| items[index].hit_bounds(&items);
        let mut found = None;
        while pass.end > start {
            if let Some(blocks) = &mut blocks {
                let end = blocks.pass_missed(pass.end, items.len(), &mut pass.met, &bounds_of, meets);
                if end < pass.end {
                    pass.end = end;
                    continue;
                }
            }
            pass.end -= 1;
            let Some(item) = items.get(pass.end) else { continue };
            if pass.around.is_none_or(|around| around.scope != item.scope()) {
                pass.around = Some(ClipsAround::of(&items, item.scope(), meets));
            }
            let ClipsAround { origin, missed, .. } = pass.around.unwrap_or_default();
            if let Some(missed) = missed {
                pass.end = missed as usize;
                continue;
            }
            if !item.can_be_hit() {
                continue;
            }
            let position = item.offset_from(origin);
            if item.item_clip().is_none_or(|clip| meets(clip.rect(position))) {
                found = Some((item.clone(), position));
                break;
            }
        }
        if let Some(blocks) = blocks {
            self.hit_bounds.set(Some(blocks));
        }
        found
    }

    /// The bounds of the block `block` of [`BLOCK`] items.
    #[cfg(test)]
    pub(crate) fn block_bounds(&self, block: usize) -> Option<LtrbRect> {
        let items = self.items.borrow();
        let mut blocks = self.hit_bounds.take()?;
        let bounds = blocks.bounds(0, block, items.len(), &|index| items[index].hit_bounds(&items));
        self.hit_bounds.set(Some(blocks));
        bounds
    }

    /// Whether the list keeps the bounds of its blocks.
    #[cfg(test)]
    pub(crate) fn has_hit_bounds(&self) -> bool {
        self.hit_bounds.is_some()
    }

    /// The item at `index` draws something else, or elsewhere.
    fn invalidate_hit_bounds(&self, index: u32) {
        if let Some(mut blocks) = self.hit_bounds.take() {
            blocks.forget(index as usize);
            self.hit_bounds.set(Some(blocks));
        }
    }

    /// The items `from..to` changed, or changed places among themselves.
    fn invalidate_hit_bounds_of(&self, from: usize, to: usize) {
        if let Some(mut blocks) = self.hit_bounds.take() {
            blocks.forget_all(from..to);
            self.hit_bounds.set(Some(blocks));
        }
    }

    /// The items from `index` on are others, or at other places of the list.
    fn invalidate_hit_bounds_from(&self, index: usize) {
        let Some(mut blocks) = self.hit_bounds.take() else { return };
        let count = self.items.borrow().len();
        if count < BLOCK {
            // The items of a short list are tested one by one.
            return;
        }
        blocks.replace_from(index, count);
        self.hit_bounds.set(Some(blocks));
    }

    /// The number of items painted before the child visual `child`.
    pub(crate) fn position(&self, child: usize) -> usize {
        let count = self.count();
        self.child_positions.borrow().get(child).map_or(count, |position| (*position as usize).min(count))
    }

    /// Notes that a visual child of the visual of the list came, or shows something else, and about where it is among the children.
    pub(crate) fn note_child(&self, child: &Ref<Visual>, near: usize) {
        self.note(|noted| noted.children.push((child.downgrade(), near)));
    }

    /// Notes that the visual of `item`, which is in the list, left its tree.
    pub(crate) fn note_left(&self, item: &Rc<CompositionDrawItem>) {
        self.note(|noted| noted.left.push((item.clone(), item.index.get() as usize)));
    }

    fn note(&self, add: impl FnOnce(&mut NotedChanges)) {
        let mut noted = self.noted.take().unwrap_or_default();
        add(&mut noted);
        self.noted.set(Some(noted));
    }

    /// What was noted since the list was made; nothing is noted from here on.
    pub(crate) fn take_noted(&self) -> Option<Box<NotedChanges>> {
        self.noted.take()
    }

    /// How many children are noted.
    pub(crate) fn noted_children(&self) -> usize {
        self.noted.with(|noted| noted.map_or(0, |noted| noted.children.len()))
    }

    /// How many child visuals are painted before the item at `index`.
    pub(crate) fn children_before(&self, index: usize) -> usize {
        self.child_positions.borrow().partition_point(|position| *position as usize <= index)
    }

    /// Makes `items` the items of `holder`, and `positions` where its child visuals are among
    /// them. Returns whether the server has to be told.
    pub(super) fn set(
        &self,
        holder: &CompositionVisual,
        items: Vec<Rc<CompositionDrawItem>>,
        positions: Vec<u32>,
    ) -> bool {
        self.noted.set(None);
        let changed = self.replace(holder, vec![ReplacedItems { range: 0..self.count(), items, children_before: 0 }]);
        self.set_child_positions(positions) || changed
    }

    /// Has other items in ranges of the list of `holder`, which are in the order of the list and apart from one another, and leaves the rest of
    /// it as it is. The child visuals are the ones they were, `children` of them. Returns whether the server has to be told.
    pub(super) fn set_ranges(&self, holder: &CompositionVisual, edits: Vec<ReplacedItems>, children: usize) -> bool {
        let count = self.count();
        let mut positions = self.child_positions.borrow().clone();
        // One without an entry is after every item, which may be before some of the new ones.
        positions.resize(children, count as u32);
        let mut before = edits.iter().peekable();
        let mut more = 0isize;
        for (child, position) in positions.iter_mut().enumerate() {
            while let Some(edit) = before.next_if(|edit| edit.children_before <= child) {
                more += edit.items.len() as isize - edit.range.len() as isize;
            }
            *position = (*position as isize + more) as u32;
        }
        let changed = self.replace(holder, edits);
        let count = self.count();
        while positions.last().is_some_and(|position| *position as usize == count) {
            positions.pop();
        }
        self.set_child_positions(positions) || changed
    }

    fn set_child_positions(&self, positions: Vec<u32>) -> bool {
        let changed = *self.child_positions.borrow() != positions;
        if changed {
            *self.child_positions.borrow_mut() = positions;
            self.positions_changed.set(true);
        }
        changed
    }

    /// Puts the items of `edits` into the list, each in the place of its range, which is what whole children of the visual of `holder` show.
    /// Whether that changed the list.
    fn replace(&self, holder: &CompositionVisual, mut edits: Vec<ReplacedItems>) -> bool {
        let before = self.count();
        edits.retain_mut(|edit| edit.leave_out_what_stays(&self.items.borrow(), holder));
        let ends = edits.first().zip(edits.last()).map(|(first, last)| (first.range.start, before - last.range.end));
        let mut unplaced: SmallVec<[Range<usize>; 2]> = SmallVec::new();
        if let Some((first, last)) = ends {
            for item in edits.iter().flat_map(|edit| &edit.items).filter(|item| !item.is_held_by(holder)) {
                item.holder.set(Some(holder.this.clone()));
                item.pending.set(item.pending.get() | FRESH);
            }
            let left = self.exchange(edits, &mut unplaced);
            for item in left.iter().filter(|item| item.is_held_by(holder)) {
                item.index.set(NO_INDEX);
            }
            let items = self.items.borrow();
            // Those after the last range are where they were when the list is as long as it was.
            let end = if items.len() == before { before - last } else { items.len() };
            for (index, item) in items.iter().enumerate().take(end).skip(first) {
                item.index.set(index as u32);
            }
            for item in left.iter().filter(|item| item.index.get() == NO_INDEX && item.is_held_by(holder)) {
                item.holder.set(None);
            }
            drop(items);
            self.note_replaced(before, first, last, self.count());
            if self.count() == before {
                self.invalidate_hit_bounds_of(first, end);
            } else {
                self.invalidate_hit_bounds_from(first);
            }
        }
        // An item that stays may cut another number of the items after it.
        if self.scopes_changed.replace(false) {
            self.place_scopes(0, self.count());
        } else {
            unplaced.into_iter().for_each(|items| self.place_scopes(items.start, items.end));
        }
        ends.is_some()
    }

    /// Exchanges the items in the ranges of `edits`, and returns the ones that were there. `unplaced` gets the ranges of the items now whose
    /// clips may be others: the new ones, what they cut, and what the ones before cut.
    fn exchange(
        &self,
        mut edits: Vec<ReplacedItems>,
        unplaced: &mut SmallVec<[Range<usize>; 2]>,
    ) -> Vec<Rc<CompositionDrawItem>> {
        let mut items = self.items.borrow_mut();
        let mut start = 0;
        let mut end_before = 0;
        for edit in &edits {
            // How far the clips among `cutting` reach after the last of them.
            let reach = |cutting: &[Rc<CompositionDrawItem>]| {
                let reach = |(index, item): (usize, &Rc<CompositionDrawItem>)| (index + 1 + item.below() as usize).saturating_sub(cutting.len());
                cutting.iter().enumerate().map(reach).max().unwrap_or(0)
            };
            start += edit.range.start - end_before;
            let end = start + edit.items.len();
            unplaced.push(start..end + reach(&edit.items).max(reach(&items[edit.range.clone()])));
            (start, end_before) = (end, edit.range.end);
        }
        if let [edit] = &mut edits[..] {
            return items.splice(edit.range.clone(), edit.items.drain(..)).collect();
        }
        let more = edits.iter().map(|edit| edit.items.len()).sum::<usize>();
        let mut left = Vec::with_capacity(edits.iter().map(|edit| edit.range.len()).sum());
        let before = std::mem::take(&mut *items);
        items.reserve(before.len() + more);
        let mut before = before.into_iter();
        let mut at = 0;
        for mut edit in edits {
            items.extend(before.by_ref().take(edit.range.start - at));
            left.extend(before.by_ref().take(edit.range.len()));
            items.append(&mut edit.items);
            at = edit.range.end;
        }
        items.extend(before);
        left
    }

    /// Has `items` be in the places they have together in the list, in another order: they are what is under some neighbours of the visual tree.
    /// `false` where they are not all the items of one range of the list, or a child visual is painted among them: nothing is done then.
    pub(super) fn reorder(&self, holder: &CompositionVisual, items: &[Rc<CompositionDrawItem>]) -> bool {
        let Some(from) = items.iter().map(|item| item.index.get()).min() else { return true };
        let from = from as usize;
        let to = from + items.len();
        {
            let mut list = self.items.borrow_mut();
            // As many items as the range has, each at a place of it: they are the range.
            let is_range = items.iter().all(|item| {
                let index = item.index.get() as usize;
                index < to && item.is_held_by(holder) && list.get(index).is_some_and(|listed| Rc::ptr_eq(listed, item))
            });
            if !is_range || self.child_positions.borrow().iter().any(|position| (from + 1..to).contains(&(*position as usize))) {
                return false;
            }
            for (index, item) in (from..).zip(items) {
                item.index.set(index as u32);
                list[index] = item.clone();
            }
        }
        let count = self.count();
        self.note_replaced(count, from, count - to, count);
        self.invalidate_hit_bounds_of(from, to);
        self.place_scopes(from, to);
        true
    }

    /// The list of `before` items has other ones between `first` ones at its start and `last` ones at its end, and `count` items now.
    fn note_replaced(&self, before: usize, first: usize, last: usize, count: usize) {
        let replaced = self.replaced.get().unwrap_or(Replaced { first: before, last: before, sent: before });
        self.replaced.set(Some(replaced.and(first, last, count)));
    }

    /// Has the items `from..to` keep their scopes.
    fn place_scopes(&self, from: usize, to: usize) {
        place_scopes(&self.items.borrow(), from, to, |index, item, scope| {
            let back = if scope == NO_SCOPE { 0 } else { index as u32 - scope };
            item.scope.set(u8::try_from(back).expect("the clip of an item cuts few of the next items"));
        });
    }

    /// Writes what changed: the range of the list the server has that is replaced and the items
    /// that replace it, the positions of the child visuals when they changed, and what changed
    /// of the items that stay (`ServerDrawItems::deserialize` reads it).
    pub(super) fn serialize(&self, host: &CompositionVisual, writer: &mut BatchStreamWriter<'_>) {
        let items = self.items.borrow();

        match self.replaced.take() {
            Some(Replaced { first, last, sent }) => {
                let added = &items[first..items.len() - last];
                writer.write(first as u32);
                writer.write((sent - first - last) as u32);
                writer.write(added.len() as u32);
                for item in added {
                    item.write_full(writer);
                    if item.is_held_by(host) {
                        item.pending.set(0);
                    }
                }
            }
            None => {
                writer.write(0u32);
                writer.write(0u32);
                writer.write(0u32);
            }
        }

        if self.positions_changed.replace(false) {
            let positions = self.child_positions.borrow();
            writer.write(1u8);
            writer.write(positions.len() as u32);
            for position in positions.iter() {
                writer.write(*position);
            }
        } else {
            writer.write(0u8);
        }

        // An item that left the list, or was written whole above, has nothing to update.
        let updated = std::mem::take(&mut *self.updated.borrow_mut());
        let mut count = 0u32;
        for item in &updated {
            let pending = item.pending.get();
            if pending & CHANGES != 0
                && pending & (COLLECTED | FRESH) == 0
                && item.is_held_by(host)
                && items.get(item.index.get() as usize).is_some_and(|listed| Rc::ptr_eq(listed, item))
            {
                item.pending.set(pending | COLLECTED);
                count += 1;
            }
        }
        writer.write(count);
        for item in &updated {
            let pending = item.pending.get();
            if pending & COLLECTED == 0 {
                continue;
            }
            item.pending.set(0);
            let bits = pending & CHANGES;
            writer.write(item.index.get());
            writer.write(bits);
            if bits & DRAW_ITEM_CONTENT != 0 {
                writer.write_server_object(item.data.get().map(|data| data.server()));
            }
            if bits & DRAW_ITEM_OFFSET != 0 {
                let (x, y) = item.offset.get();
                writer.write(x);
                writer.write(y);
            }
            if bits & DRAW_ITEM_CLIP != 0 {
                item.write_clip(writer);
            }
            if bits & DRAW_ITEM_VISIBLE != 0 {
                writer.write(u8::from(item.is_visible()));
            }
            if bits & DRAW_ITEM_BELOW != 0 {
                writer.write(item.below());
            }
        }
    }
}
