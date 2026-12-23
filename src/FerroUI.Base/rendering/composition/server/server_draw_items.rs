//! The drawings a composition visual shows for the visuals below its own that have no
//! composition visual: the drawing items (docs/porting/desktop-performance.md, section 9.42).
//!
//! A visual that draws, and needs nothing else of a composition visual, is an item of the
//! composition visual of the nearest visual above it that has one: its drawing, where it is in
//! that visual, and its size when it clips to it. The items and the child visuals are painted
//! in one order: `child_positions` says how many items come before each child.
//!
//! The clip of an item cuts the items of the visuals under its own as well, which follow it
//! (section 9.115). An item keeps the nearest one whose clip cuts it, its scope, and a clip what
//! the clips around it leave of it: the bounds of an item are asked without a walk.

use super::{IDirtyRectTracker, IServerRenderResource, IServerRenderResourceObserver, ServerCompositionVisual, ServerCompositor};
use crate::platform::{IDrawingContextImpl, IDrawingFragment, LtrbRect};
use crate::rendering::composition::drawing::ServerCompositionRenderData;
use crate::rendering::composition::item_scopes::{place_scopes, ItemClip, ScopedItem, NO_SCOPE};
use crate::rendering::composition::transport::BatchStreamReader;
use crate::utilities::OptionCell;
use crate::{CornerRadius, Matrix, Rect, RoundedRect};
use smallvec::SmallVec;
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::{Rc, Weak};

/// What an update of an item carries: its drawing is another one.
pub(crate) const DRAW_ITEM_CONTENT: u8 = 1;
/// What an update of an item carries: the same drawing is drawn again.
pub(crate) const DRAW_ITEM_REDRAWN: u8 = 2;
/// What an update of an item carries: it is somewhere else in its holder.
pub(crate) const DRAW_ITEM_OFFSET: u8 = 4;
/// What an update of an item carries: its clip is another one.
pub(crate) const DRAW_ITEM_CLIP: u8 = 8;
/// What an update of an item carries: its effective visibility changed.
pub(crate) const DRAW_ITEM_VISIBLE: u8 = 16;
/// What an update of an item carries: its clip cuts another number of the items after it.
pub(crate) const DRAW_ITEM_BELOW: u8 = 32;

/// The rectangles of removed items that are kept apart; the ones after them are united with
/// the last.
const REMOVED_RECTS: usize = 16;

/// The items of a range whose bounds are kept (docs/porting/desktop-performance.md, section
/// 9.90): the items are in the order they are painted in, which is the order of the tree, so
/// the items of a range lie close together and their bounds are small.
const RANGE: usize = 64;

/// The ranges that follow each other whose bounds are kept as one as well (section 9.129): a frame asks these first, so a list of
/// 60,000 items is 15 questions where nothing changed and nothing is drawn, not 900.
const BLOCK: usize = 64;

/// What is kept of a range of [`RANGE`] items, and of a block of [`BLOCK`] ranges.
#[derive(Clone, Copy)]
struct ItemRange {
    /// The bounds of the items of the range, in the holder, when `known`.
    bounds: Option<LtrbRect>,
    /// Whether `bounds` is what the items have now: no item of the range changed since.
    known: bool,
    /// Whether an item of the range changed since the dirty region was last told.
    changed: bool,
}

impl ItemRange {
    const CHANGED: ItemRange = ItemRange { bounds: None, known: false, changed: true };
}

/// Draws `commands` from the fragment the backend kept of them when it can, and keeps a new
/// one when it cannot.
///
/// Deviation (DEVIATIONS.md, Server composition visuals): upstream replays the commands every
/// time (`RenderCore`).
pub(super) fn draw_with_fragment(
    commands: &ServerCompositionRenderData,
    fragment: &OptionCell<Rc<dyn IDrawingFragment>>,
    canvas: &mut dyn IDrawingContextImpl,
) {
    if let Some(fragments) = canvas.as_drawing_context_impl_with_fragments() {
        if fragment.get().is_some_and(|fragment| fragments.draw_fragment(&fragment)) {
            return;
        }
        fragments.begin_fragment();
        commands.render(fragments);
        fragment.set(fragments.end_fragment());
        return;
    }
    commands.render(canvas);
}

/// The product of a translation by `(x, y)` and `transform`: only the last row is another one.
#[inline]
fn moved((x, y): (f64, f64), transform: Matrix) -> Matrix {
    Matrix {
        m31: x * transform.m11 + y * transform.m21 + transform.m31,
        m32: x * transform.m12 + y * transform.m22 + transform.m32,
        m33: x * transform.m13 + y * transform.m23 + transform.m33,
        ..transform
    }
}

/// The clip of an item, which cuts its drawing and the items of the visuals under its own.
struct ServerItemClip {
    clip: ItemClip,
    below: Cell<u32>,
    /// Where it is in the holder: what it cuts is placed in it (section 9.130).
    at: Cell<(f64, f64)>,
    /// What the clips around it leave of it, in the holder.
    inner: Cell<Option<LtrbRect>>,
    /// Another number for another clip or another place of it: the items it cuts are drawn again
    /// when it is not the one they were placed with.
    stamp: Cell<u32>,
}

/// The drawing of a visual without a composition visual, in the composition visual that
/// shows it.
pub struct ServerDrawItem {
    holder: Weak<ServerCompositionVisual>,
    data: OptionCell<Rc<ServerCompositionRenderData>>,
    /// What the backend kept of the drawing: dropped when the drawing or a resource of it
    /// changes.
    fragment: OptionCell<Rc<dyn IDrawingFragment>>,
    /// Where the drawing is in the clip around it, that of the item `scope`, or in the holder.
    offset: Cell<(f64, f64)>,
    /// The clip of a visual that clips to its bounds.
    clip: OptionCell<Rc<ServerItemClip>>,
    /// The bounds the dirty region was last told of, in the holder.
    announced: Cell<Option<LtrbRect>>,
    /// Whether something of the item changed since.
    dirty: Cell<bool>,
    /// Whether the item's visual is effectively visible.
    visible: Cell<bool>,
    /// Where the item is among the items of its holder: the range it belongs to is told when
    /// its drawing changes.
    index: Cell<u32>,
    /// The nearest item before this one whose clip cuts it ([`NO_SCOPE`]), and the stamp that
    /// clip had when the item was placed in it, 0 for none.
    scope: Cell<u32>,
    scope_stamp: Cell<u32>,
    /// The frame of its last change, for the count of unchanged drawings (0 when the count is
    /// off; `unchanged_drawings`, #821).
    changed: super::unchanged_drawings::ChangedFrame,
}

impl ServerDrawItem {
    fn read(
        holder: &Weak<ServerCompositionVisual>,
        compositor: Option<&Rc<ServerCompositor>>,
        reader: &mut BatchStreamReader<'_>,
    ) -> Rc<ServerDrawItem> {
        let item = Rc::new(ServerDrawItem {
            holder: holder.clone(),
            data: OptionCell::new(),
            fragment: OptionCell::new(),
            offset: Cell::new((0.0, 0.0)),
            clip: OptionCell::new(),
            announced: Cell::new(None),
            dirty: Cell::new(true),
            visible: Cell::new(true),
            index: Cell::new(0),
            scope: Cell::new(NO_SCOPE),
            scope_stamp: Cell::new(0),
            changed: super::unchanged_drawings::ChangedFrame::now(),
        });
        item.read_data(compositor, reader);
        item.read_offset(reader);
        item.read_clip(reader);
        item.visible.set(reader.read::<u8>() != 0);
        item.set_below(reader.read::<u32>());
        item
    }

    fn read_data(self: &Rc<Self>, compositor: Option<&Rc<ServerCompositor>>, reader: &mut BatchStreamReader<'_>) {
        let data = reader.read_server_object().map(|id| {
            match compositor.and_then(|compositor| compositor.get::<ServerCompositionRenderData>(id)) {
                Some(data) => data,
                None => panic!("a batch refers to render data {id:?}, which does not exist"),
            }
        });
        let observer: Rc<dyn IServerRenderResourceObserver> = self.clone();
        if let Some(old) = self.data.get() {
            old.remove_observer(&observer);
        }
        if let Some(data) = &data {
            data.add_observer(&observer);
        }
        self.data.set(data);
        self.fragment.set(None);
    }

    fn read_offset(&self, reader: &mut BatchStreamReader<'_>) {
        let x = reader.read::<f64>();
        let y = reader.read::<f64>();
        self.offset.set((x, y));
    }

    fn read_clip(&self, reader: &mut BatchStreamReader<'_>) {
        let kind = reader.read::<u8>();
        if kind == 0 {
            self.clip.set(None);
            return;
        }
        let size = (reader.read::<f64>(), reader.read::<f64>());
        let corners = if kind == 2 { reader.read::<CornerRadius>() } else { CornerRadius::default() };
        self.clip.set(Some(Rc::new(ServerItemClip {
            clip: ItemClip { size, corners },
            below: Cell::new(self.below()),
            at: Cell::new((0.0, 0.0)),
            inner: Cell::new(None),
            stamp: Cell::new(0),
        })));
    }

    fn set_below(&self, below: u32) {
        self.clip.with(|clip| clip.into_iter().for_each(|clip| clip.below.set(below)));
    }

    /// The bounds of the item in the holder, as it is now: what its clip and those around it, of
    /// other items of `items`, leave of its drawing. An item that did not change since the dirty
    /// region was told of it has the bounds that were told.
    #[inline]
    fn bounds(&self, items: &[Rc<ServerDrawItem>]) -> Option<LtrbRect> {
        if self.dirty.get() {
            return self.clipped_bounds(items);
        }
        let told = self.announced.get();
        debug_assert!(
            [told, self.clipped_bounds(items)]
                .map(|bounds| bounds.map(|b| [b.left, b.top, b.right, b.bottom].map(f64::to_bits)))
                .windows(2)
                .all(|two| two[0] == two[1]),
            "the bounds of an item changed and it was not told: {told:?}"
        );
        told
    }

    /// Where the item is in the holder. The clips around it are placed.
    #[inline]
    fn at(&self, items: &[Rc<ServerDrawItem>]) -> (f64, f64) {
        let (x, y) = self.offset.get();
        match items.get(self.scope.get() as usize) {
            Some(around) => {
                let (left, top) = around.clip.with(|clip| clip.map_or((0.0, 0.0), |clip| clip.at.get()));
                (left + x, top + y)
            }
            None => (x, y),
        }
    }

    /// What the clip of the item and those around it leave of its drawing.
    fn clipped_bounds(&self, items: &[Rc<ServerDrawItem>]) -> Option<LtrbRect> {
        let bounds = self.own_bounds(items)?;
        match items.get(self.scope.get() as usize) {
            Some(scope) => bounds.intersect_or_null(scope.clip.with(|clip| clip?.inner.get())?),
            None => Some(bounds),
        }
    }

    /// The bounds of the drawing in the holder, inside the clip of the item.
    fn own_bounds(&self, items: &[Rc<ServerDrawItem>]) -> Option<LtrbRect> {
        if !self.visible.get() {
            return None;
        }
        let bounds = self.data.get()?.bounds()?;
        let (x, y) = self.at(items);
        let bounds = LtrbRect::new(bounds.left + x, bounds.top + y, bounds.right + x, bounds.bottom + y);
        match self.clip.with(|clip| clip.map(|clip| clip.clip.rect((x, y)))) {
            Some(clip) => bounds.intersect_or_null(clip),
            None => Some(bounds),
        }
    }

    /// The item is in the clip of the item `scope` of `items` ([`NO_SCOPE`] for none) from here
    /// on. It is drawn again when that clip is another one than before. `next_stamp` gives a
    /// number no clip of the list had.
    fn place(&self, items: &[Rc<ServerDrawItem>], scope: u32, next_stamp: impl FnOnce() -> u32) -> bool {
        self.scope.set(scope);
        let around = items.get(scope as usize).and_then(|around| around.clip.get());
        let stamp = around.as_ref().map_or(0, |around| around.stamp.get());
        let is_new = self.scope_stamp.replace(stamp) != stamp;
        self.clip.with(|clip| {
            let Some(clip) = clip else { return };
            clip.at.set(self.at(items));
            let rect = clip.clip.rect(clip.at.get()).null_if_zero_size();
            let inner = match &around {
                Some(around) => around.inner.get().and_then(|around| around.intersect_or_null(rect?)),
                None => rect,
            };
            if clip.inner.replace(inner) != inner || is_new || clip.stamp.get() == 0 {
                clip.stamp.set(next_stamp());
            }
        });
        if is_new {
            self.dirty.set(true);
            self.changed.note();
        }
        is_new
    }

    /// The transform of the item where `holder` is that of its holder.
    #[inline]
    fn transform(&self, items: &[Rc<ServerDrawItem>], holder: Matrix) -> Matrix {
        moved(self.at(items), holder)
    }

    /// Clips `canvas`, whose transform is that of the item, to the clip of the item, if it has
    /// one. Whether it has.
    fn push_clip(&self, canvas: &mut dyn IDrawingContextImpl) -> bool {
        self.clip.with(|clip| {
            let Some(ItemClip { size: (width, height), corners }) = clip.map(|clip| clip.clip) else { return false };
            let rect = Rect::new(0.0, 0.0, width, height);
            if corners == CornerRadius::default() {
                canvas.push_clip(rect);
            } else {
                canvas.push_clip_rounded(RoundedRect::from_corner_radius(rect, corners));
            }
            true
        })
    }

    pub fn data(&self) -> Option<Rc<ServerCompositionRenderData>> {
        self.data.get()
    }

    /// Where the item is in the clip around it, or in the holder.
    pub fn offset(&self) -> (f64, f64) {
        self.offset.get()
    }

    /// Where the item is in the holder, whose items are `items`.
    #[cfg(test)]
    pub(crate) fn position(&self, items: &[Rc<ServerDrawItem>]) -> (f64, f64) {
        self.at(items)
    }

    pub fn clip(&self) -> Option<(f64, f64)> {
        self.clip.with(|clip| clip.map(|clip| clip.clip.size))
    }
}

impl ScopedItem for ServerDrawItem {
    fn below(&self) -> u32 {
        self.clip.with(|clip| clip.map_or(0, |clip| clip.below.get()))
    }

    fn scope(&self) -> u32 {
        self.scope.get()
    }
}

impl IServerRenderResourceObserver for ServerDrawItem {
    fn dependency_queued_invalidate(&self, _sender: &dyn IServerRenderResource) {
        self.fragment.set(None);
        self.dirty.set(true);
        self.changed.note();
        if let Some(holder) = self.holder.upgrade() {
            // The bounds of the drawing may be other ones.
            if let Some(items) = holder.draw_items() {
                items.item_changed(self.index.get() as usize);
            }
            holder.content_items_changed();
        }
    }
}

/// The items of a composition visual.
#[derive(Default)]
pub struct ServerDrawItems {
    items: RefCell<Vec<Rc<ServerDrawItem>>>,
    /// For each child visual, the number of items painted before it. A child without an entry
    /// is painted after every item.
    child_positions: RefCell<Vec<u32>>,
    /// The bounds of the items that were removed since the dirty region was last told.
    removed: RefCell<Vec<LtrbRect>>,
    /// What is kept of each range of [`RANGE`] items, in their order: a frame asks the ranges
    /// and looks only at the items of those that changed or that it draws, where it looked at
    /// every item three times (their bounds, their changes, what of them meets the dirty area).
    ranges: RefCell<Vec<ItemRange>>,
    /// The same of each block of [`BLOCK`] ranges. What is known of a block is known of its ranges.
    blocks: RefCell<Vec<ItemRange>>,
    /// The last stamp a clip was given ([`ServerItemClip::stamp`]).
    stamps: Cell<u32>,
}

impl ServerDrawItems {
    pub fn count(&self) -> usize {
        self.items.borrow().len()
    }

    pub fn items(&self) -> Vec<Rc<ServerDrawItem>> {
        self.items.borrow().clone()
    }

    pub fn child_positions(&self) -> Vec<u32> {
        self.child_positions.borrow().clone()
    }

    /// Reads the changes of the items: the range that is replaced, the positions of the child
    /// visuals when they changed, and what changed of the items that stay.
    pub(super) fn deserialize(&self, visual: &ServerCompositionVisual, reader: &mut BatchStreamReader<'_>) {
        let compositor = visual.compositor();
        let holder = visual.weak();

        let start = reader.read::<u32>() as usize;
        let remove = reader.read::<u32>() as usize;
        let count = reader.read::<u32>() as usize;
        // The items that are to be placed in the clips around them, when the list is another one.
        let mut unplaced: Option<Range<usize>> = None;
        if remove != 0 || count != 0 {
            let mut added = Vec::with_capacity(count);
            for _ in 0..count {
                added.push(ServerDrawItem::read(&holder, compositor.as_ref(), reader));
            }
            let mut items = self.items.borrow_mut();
            let start = start.min(items.len());
            let end = (start + remove).min(items.len());
            let mut removed = self.removed.borrow_mut();
            // As many items as before: those after them stay where they are, and only what a clip among them cuts is placed again.
            let mut placed_to = if end - start == count { end } else { usize::MAX };
            if placed_to != usize::MAX {
                for (index, (old, new)) in (start..).zip(items[start..end].iter().zip(&added)) {
                    placed_to = placed_to.max(index + 1 + old.below().max(new.below()) as usize);
                }
            }
            for item in items.splice(start..end, added) {
                if let Some(bounds) = item.announced.get() {
                    if removed.len() < REMOVED_RECTS {
                        removed.push(bounds);
                    } else if let Some(last) = removed.last_mut() {
                        *last = last.union(bounds);
                    }
                }
            }
            // The items from the first new one on, up to the last that may be somewhere else among the items, and so in other ranges.
            for (index, item) in items.iter().enumerate().take(placed_to).skip(start) {
                item.index.set(index as u32);
            }
            let (mut ranges, mut blocks) = (self.ranges.borrow_mut(), self.blocks.borrow_mut());
            if placed_to == usize::MAX {
                ranges.truncate(start / RANGE);
                blocks.truncate(start / (RANGE * BLOCK));
                ranges.resize(items.len().div_ceil(RANGE), ItemRange::CHANGED);
                blocks.resize(items.len().div_ceil(RANGE * BLOCK), ItemRange::CHANGED);
            } else {
                let changed = start / RANGE..placed_to.div_ceil(RANGE).min(ranges.len());
                blocks[changed.start / BLOCK..changed.end.div_ceil(BLOCK)].fill(ItemRange::CHANGED);
                ranges[changed].fill(ItemRange::CHANGED);
            }
            unplaced = Some(start..placed_to);
        }

        if reader.read::<u8>() != 0 {
            let len = reader.read::<u32>() as usize;
            let mut positions = self.child_positions.borrow_mut();
            positions.clear();
            positions.reserve_exact(len);
            for _ in 0..len {
                positions.push(reader.read::<u32>());
            }
        }

        // The items whose clips changed, and those their clips cut before or cut now.
        let mut clips: SmallVec<[Range<usize>; 4]> = SmallVec::new();
        let updates = reader.read::<u32>();
        for _ in 0..updates {
            let index = reader.read::<u32>() as usize;
            let bits = reader.read::<u8>();
            let item = match self.items.borrow().get(index) {
                Some(item) => item.clone(),
                None => panic!("a batch updates the drawing item {index}, which does not exist"),
            };
            if bits & DRAW_ITEM_CONTENT != 0 {
                item.read_data(compositor.as_ref(), reader);
            }
            if bits & DRAW_ITEM_REDRAWN != 0 {
                item.fragment.set(None);
            }
            let cut = item.below();
            if bits & DRAW_ITEM_OFFSET != 0 {
                item.read_offset(reader);
                // Its clip is another one with it.
                item.clip.with(|clip| clip.into_iter().for_each(|clip| clip.stamp.set(0)));
            }
            if bits & DRAW_ITEM_CLIP != 0 {
                item.read_clip(reader);
            }
            if bits & DRAW_ITEM_VISIBLE != 0 {
                item.visible.set(reader.read::<u8>() != 0);
            }
            if bits & DRAW_ITEM_BELOW != 0 {
                item.set_below(reader.read::<u32>());
            }
            if bits & (DRAW_ITEM_OFFSET | DRAW_ITEM_CLIP | DRAW_ITEM_BELOW) != 0 && (cut != 0 || item.clip.is_some()) {
                clips.push(index..index + 1 + cut.max(item.below()) as usize);
            }
            // What the clip cuts is told by the items it cuts.
            if bits != DRAW_ITEM_BELOW {
                item.dirty.set(true);
                item.changed.note();
                self.item_changed(index);
            }
        }
        // In the order of the list: an item is placed after the ones around it.
        let unplaced = unplaced.unwrap_or(usize::MAX..usize::MAX);
        for cut in clips.iter().filter(|cut| cut.start < unplaced.start) {
            self.place(cut.clone());
        }
        if unplaced.start != usize::MAX {
            self.place(unplaced.clone());
        }
        for cut in clips.into_iter().filter(|cut| cut.start >= unplaced.start && cut.end > unplaced.end) {
            self.place(cut);
        }

        visual.set_has_draw_items(!self.items.borrow().is_empty());
        visual.content_items_changed();
    }

    /// Places the items of `range` in the clips around them, whose items may be before it.
    fn place(&self, range: Range<usize>) {
        let items = self.items.borrow();
        place_scopes(&items, range.start, range.end, |index, item, scope| {
            let next_stamp = || {
                self.stamps.set(self.stamps.get().wrapping_add(1).max(1));
                self.stamps.get()
            };
            if item.place(&items, scope, next_stamp) {
                self.item_changed(index);
            }
        });
    }

    /// The item `index` changed: what is kept of its range is not what the items have.
    fn item_changed(&self, index: usize) {
        for (kept, at) in [(&self.ranges, index / RANGE), (&self.blocks, index / (RANGE * BLOCK))] {
            if let Some(kept) = kept.borrow_mut().get_mut(at) {
                kept.known = false;
                kept.changed = true;
            }
        }
    }

    /// The bounds of the items of the block `block`, in the holder: the kept ones, or those of its ranges now, kept.
    fn block_bounds(&self, items: &[Rc<ServerDrawItem>], block: usize) -> Option<LtrbRect> {
        if let Some(kept) = self.blocks.borrow().get(block).filter(|kept| kept.known) {
            return kept.bounds;
        }
        let ranges = items.len().div_ceil(RANGE);
        let mut bounds = None;
        for range in (block * BLOCK).min(ranges)..((block + 1) * BLOCK).min(ranges) {
            bounds = LtrbRect::full_union(bounds, self.range_bounds(items, range));
        }
        if let Some(kept) = self.blocks.borrow_mut().get_mut(block) {
            kept.bounds = bounds;
            kept.known = true;
        }
        bounds
    }

    /// Whether something of the range or block `at` changed since this was last asked.
    fn take_changed(kept: &RefCell<Vec<ItemRange>>, at: usize) -> bool {
        kept.borrow_mut().get_mut(at).is_none_or(|kept| std::mem::replace(&mut kept.changed, false))
    }

    /// The bounds of the items of the range `range`, in the holder: the kept ones, or those of
    /// its items now, kept.
    fn range_bounds(&self, items: &[Rc<ServerDrawItem>], range: usize) -> Option<LtrbRect> {
        if let Some(kept) = self.ranges.borrow().get(range).filter(|kept| kept.known) {
            return kept.bounds;
        }
        let start = range * RANGE;
        let end = (start + RANGE).min(items.len());
        let mut bounds = None;
        for item in &items[start.min(end)..end] {
            bounds = LtrbRect::full_union(bounds, item.bounds(items));
        }
        if let Some(kept) = self.ranges.borrow_mut().get_mut(range) {
            kept.bounds = bounds;
            kept.known = true;
        }
        bounds
    }

    /// The bounds of the items, in the holder.
    pub(super) fn bounds(&self) -> Option<LtrbRect> {
        let items = self.items.borrow();
        let mut bounds = None;
        for block in 0..items.len().div_ceil(RANGE * BLOCK) {
            bounds = LtrbRect::full_union(bounds, self.block_bounds(&items, block));
        }
        bounds
    }

    /// Tells `add` what the changes of the items since the last time changed on screen, in the
    /// holder: where the removed items were, and where each changed item was and is.
    pub(super) fn drain_dirty_rects(&self, add: &mut dyn FnMut(LtrbRect)) {
        for rect in self.removed.borrow_mut().drain(..) {
            add(rect);
        }
        let items = self.items.borrow();
        // Only a range that was told of a change has an item that changed, and only a block with such a range was told.
        let ranges = items.len().div_ceil(RANGE);
        let changed = (0..ranges.div_ceil(BLOCK))
            .filter(|&block| Self::take_changed(&self.blocks, block))
            .flat_map(|block| block * BLOCK..((block + 1) * BLOCK).min(ranges))
            .filter(|&range| Self::take_changed(&self.ranges, range));
        for range in changed {
            let start = range * RANGE;
            for index in start..(start + RANGE).min(items.len()) {
                let item = &items[index];
                if !item.dirty.get() {
                    continue;
                }
                // What moves with its clip is one thing that moved (section 9.130).
                let end = (index + 1 + item.below() as usize).min(items.len());
                if end - index > 1 && Self::drain_moved_together(&items, index..end, add) {
                    continue;
                }
                let bounds = item.bounds(&items);
                item.dirty.set(false);
                let old = item.announced.replace(bounds);
                old.into_iter().for_each(&mut *add);
                bounds.filter(|_| bounds != old).into_iter().for_each(&mut *add);
            }
        }
    }

    /// For the items of `range`, one with a clip and those it cuts: when all of them changed, and so did where they
    /// are together, tells `add` where they were together and where they are, as for a visual that moves with what is
    /// under it, and has them forget the change. `false` when they are to be told one by one.
    fn drain_moved_together(items: &[Rc<ServerDrawItem>], range: Range<usize>, add: &mut dyn FnMut(LtrbRect)) -> bool {
        let together = &items[range];
        if !together.iter().all(|item| item.dirty.get()) {
            return false;
        }
        let (mut old, mut new) = (None, None);
        let mut now: SmallVec<[Option<LtrbRect>; 33]> = SmallVec::new();
        for item in together {
            let bounds = item.bounds(items);
            old = LtrbRect::full_union(old, item.announced.get());
            new = LtrbRect::full_union(new, bounds);
            now.push(bounds);
        }
        if old == new {
            return false;
        }
        for (item, bounds) in together.iter().zip(now) {
            item.dirty.set(false);
            item.announced.set(bounds);
        }
        old.into_iter().chain(new).for_each(add);
        true
    }

    fn position(&self, child: usize, count: usize) -> usize {
        self.child_positions.borrow().get(child).map_or(count, |position| (*position as usize).min(count))
    }

    /// The items painted just before the child visual `child`: after the child before it.
    pub(super) fn range_before_child(&self, child: usize) -> Range<usize> {
        let count = self.count();
        let end = self.position(child, count);
        let start = if child == 0 { 0 } else { self.position(child - 1, count).min(end) };
        start..end
    }

    /// The items painted after the last of the `children` child visuals.
    pub(super) fn range_after_children(&self, children: usize) -> Range<usize> {
        let count = self.count();
        let start = if children == 0 { 0 } else { self.position(children - 1, count) };
        start..count
    }

    /// Draws the items of `range` onto `canvas`, whose transform is `transform`, that of the
    /// holder: the ones that meet `clip` and the dirty region. Returns whether the transform of
    /// the canvas is another one now and how many items were replayed.
    pub(super) fn render(
        &self,
        range: Range<usize>,
        canvas: &mut dyn IDrawingContextImpl,
        transform: Matrix,
        clip: LtrbRect,
        dirty_rects: Option<&dyn IDirtyRectTracker>,
        mut batch_accumulator: Option<&mut super::PrimitiveBatchAccumulator>,
    ) -> (bool, u32) {
        let items = self.items.borrow();
        let meets = |bounds: LtrbRect| {
            let world = bounds.transform_to_aabb(transform);
            clip.intersects(world) && dirty_rects.is_none_or(|dirty_rects| dirty_rects.intersects(world))
        };
        let use_batches = batch_accumulator.is_some()
            && canvas.prefers_primitive_batches()
            && canvas.as_drawing_context_impl_with_fragments().is_none();
        let mut moved = false;
        // The items whose clips are pushed now, from the outermost.
        let mut open: SmallVec<[u32; 8]> = SmallVec::new();
        let mut drawn = 0u32;
        let mut next = range.start.min(range.end);
        // The items before this one are of a block that meets both.
        let mut met = next;
        while next < range.end {
            if next >= met {
                let block = next / (RANGE * BLOCK);
                met = (block + 1) * RANGE * BLOCK;
                if !self.block_bounds(&items, block).is_some_and(meets) {
                    next = met;
                    continue;
                }
            }
            // The items of `range` that are of one range of kept bounds: none of them is drawn
            // when the bounds of the range are outside the clip and the dirty region.
            let kept = next / RANGE;
            let end = ((kept + 1) * RANGE).min(range.end);
            let part = next..end;
            next = end;
            if !self.range_bounds(&items, kept).is_some_and(meets) {
                continue;
            }
            for index in part {
                let item = &items[index];
                if !item.bounds(&items).is_some_and(meets) {
                    continue;
                }
                let Some(data) = item.data.get() else { continue };
                crate::perf_count!(RenderItemsDrawn);
                drawn = drawn.saturating_add(1);
                // The clip of an item that cuts others is pushed for them all.
                let clips_others = item.below() != 0;
                let scope = if clips_others { index as u32 } else { item.scope.get() };
                if open.last().copied().unwrap_or(NO_SCOPE) != scope {
                    if let Some(acc) = batch_accumulator.as_deref_mut().filter(|acc| !acc.is_empty()) {
                        acc.flush_to(canvas);
                    }
                    Self::change_scope(&items, &mut open, scope, canvas, transform);
                    moved = true;
                }
                let item_transform = item.transform(&items, transform);
                let has_corners = !clips_others
                    && item.clip.with(|clip| clip.is_some_and(|clip| clip.clip.corners != CornerRadius::default()));

                if use_batches && !has_corners && item.fragment.get().is_none() {
                    let item_clip = item.clip().filter(|_| !clips_others);
                    let item_clip = item_clip.map(|(width, height)| Rect::new(0.0, 0.0, width, height));
                    if let Some(acc) = batch_accumulator.as_deref_mut() {
                        let batched = data
                            .with_stream(|stream| acc.try_accumulate_stream(stream, item_transform, item_clip, clip))
                            .unwrap_or(false);
                        if batched {
                            continue;
                        }
                    }
                }
                if let Some(acc) = batch_accumulator.as_deref_mut().filter(|acc| !acc.is_empty()) {
                    acc.flush_to(canvas);
                }

                canvas.set_transform(item_transform);
                moved = true;
                let is_clipped = !clips_others && item.push_clip(canvas);
                super::unchanged_drawings::replay(
                    item.changed.get(),
                    || data.recorded_bytes(),
                    || draw_with_fragment(&data, &item.fragment, canvas),
                );
                if is_clipped {
                    canvas.pop_clip();
                }
            }
        }
        if let Some(acc) = batch_accumulator {
            if !acc.is_empty() {
                acc.flush_to(canvas);
                moved = true;
            }
        }
        for _ in open {
            canvas.pop_clip();
        }
        (moved, drawn)
    }

    /// Pops the clips of `open` that do not cut what is in the clip of the item `scope`, and
    /// pushes the ones it is in.
    fn change_scope(
        items: &[Rc<ServerDrawItem>],
        open: &mut SmallVec<[u32; 8]>,
        scope: u32,
        canvas: &mut dyn IDrawingContextImpl,
        transform: Matrix,
    ) {
        while let Some(&last) = open.last() {
            if scope != NO_SCOPE && last <= scope && scope <= last + items[last as usize].below() {
                break;
            }
            canvas.pop_clip();
            open.pop();
        }
        let (pushed, outer) = (open.len(), open.last().copied().unwrap_or(NO_SCOPE));
        let mut scope = scope;
        while scope != outer && scope != NO_SCOPE {
            open.push(scope);
            scope = items[scope as usize].scope.get();
        }
        open[pushed..].reverse();
        for index in &open[pushed..] {
            let item = &items[*index as usize];
            canvas.set_transform(item.transform(items, transform));
            item.push_clip(canvas);
        }
    }

    pub(super) fn clear_fragments(&self) {
        for item in self.items.borrow().iter() {
            item.fragment.set(None);
        }
    }

    pub(super) fn clear(&self) {
        self.items.borrow_mut().clear();
        self.child_positions.borrow_mut().clear();
        self.removed.borrow_mut().clear();
        self.ranges.borrow_mut().clear();
        self.blocks.borrow_mut().clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moved_transform_is_the_product_with_the_translation() {
        let transforms = [
            Matrix::IDENTITY,
            Matrix::new(2.0, 0.0, 0.0, 2.0, 0.5, -7.25),
            Matrix::new(1.25, 0.3, -0.7, 0.9, 1234.567, 0.1),
            Matrix::new_3x3(1.0, 0.1, 0.001, 0.2, 1.1, 0.002, 30.0, 40.0, 0.9),
        ];
        for transform in transforms {
            for offset in [(0.0, 0.0), (0.1, 17.3), (-1920.5, 1.0 / 3.0)] {
                assert_eq!(Matrix::create_translation(offset.0, offset.1) * transform, moved(offset, transform));
            }
        }
    }
}
