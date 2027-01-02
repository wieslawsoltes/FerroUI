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

use super::child_order::{find_moved, ChildOrder};
use super::dirty_rects::InPlaces;
use super::{IDirtyRectTracker, IServerRenderResource, IServerRenderResourceObserver, ServerCompositionVisual, ServerCompositor};
use crate::platform::{IDrawingContextImpl, IDrawingFragment, LtrbRect};
use crate::drawing::ServerCompositionRenderData;
use crate::item_runs::{read_runs, ItemRun, Runs, WHOLE_ITEM};
use crate::item_scopes::{place_scopes, ItemClip, ScopedItem, NO_SCOPE};
use crate::transport::BatchStreamReader;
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

#[cfg(any(test, feature = "testing"))]
crate::ferro_thread_local! {
    /// How many ranges of items the render walk looked through for what is to be drawn.
    static RANGES_DRAWN: Cell<usize> = const { Cell::new(0) };
}

/// How many ranges of items the render walk looked through since the last call.
#[cfg(any(test, feature = "testing"))]
pub fn take_item_ranges_drawn() -> usize {
    RANGES_DRAWN.with(|ranges| ranges.replace(0))
}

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

/// Clips `canvas`, whose transform is that of an item, to the clip of the item.
fn push_clip(clip: &ItemClip, canvas: &mut dyn IDrawingContextImpl) {
    let rect = Rect::new(0.0, 0.0, clip.size.0, clip.size.1);
    if clip.corners == CornerRadius::default() {
        canvas.push_clip(rect);
    } else {
        canvas.push_clip_rounded(RoundedRect::from_corner_radius(rect, clip.corners));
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

/// An item as [`ServerDrawItems::visit_in`] tells it.
pub(super) struct ItemInHolder<'a> {
    pub(super) data: &'a ServerCompositionRenderData,
    /// Where the drawing is in the holder.
    pub(super) at: (f64, f64),
    /// What the clip of the item and those around it leave, in the holder.
    pub(super) clip: Option<LtrbRect>,
    /// Whether one of these clips has corners.
    pub(super) has_corners: bool,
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

fn read_data(
    compositor: Option<&Rc<ServerCompositor>>,
    reader: &mut BatchStreamReader<'_>,
) -> Option<Rc<ServerCompositionRenderData>> {
    reader.read_server_object().map(|id| {
        match compositor.and_then(|compositor| compositor.get::<ServerCompositionRenderData>(id)) {
            Some(data) => data,
            None => panic!("a batch refers to render data {id:?}, which does not exist"),
        }
    })
}

fn read_offset(reader: &mut BatchStreamReader<'_>) -> (f64, f64) {
    let x = reader.read::<f64>();
    let y = reader.read::<f64>();
    (x, y)
}

fn read_clip(reader: &mut BatchStreamReader<'_>) -> Option<ItemClip> {
    let kind = reader.read::<u8>();
    if kind == 0 {
        return None;
    }
    let size = (reader.read::<f64>(), reader.read::<f64>());
    let corners = if kind == 2 { reader.read::<CornerRadius>() } else { CornerRadius::default() };
    Some(ItemClip { size, corners })
}

impl ServerDrawItem {
    /// An item the UI thread has listed, which is read next.
    fn new(holder: &Weak<ServerCompositionVisual>) -> Rc<ServerDrawItem> {
        Rc::new(ServerDrawItem {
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
        })
    }

    /// Reads the parts of the item that `bits` names (`item_runs::write_item` writes them).
    fn read(self: &Rc<Self>, bits: u8, compositor: Option<&Rc<ServerCompositor>>, reader: &mut BatchStreamReader<'_>) {
        if bits & DRAW_ITEM_CONTENT != 0 {
            self.set_data(read_data(compositor, reader));
        }
        if bits & DRAW_ITEM_REDRAWN != 0 {
            self.fragment.set(None);
        }
        if bits & DRAW_ITEM_OFFSET != 0 {
            self.set_offset(read_offset(reader));
        }
        if bits & DRAW_ITEM_CLIP != 0 {
            self.set_clip(read_clip(reader));
        }
        if bits & DRAW_ITEM_VISIBLE != 0 {
            self.visible.set(reader.read::<u8>() != 0);
        }
        if bits & DRAW_ITEM_BELOW != 0 {
            self.set_below(reader.read::<u32>());
        }
    }

    /// The item is drawn again: the dirty region is told where it was and where it is.
    fn touch(&self) {
        self.dirty.set(true);
        self.changed.note();
    }

    fn set_data(self: &Rc<Self>, data: Option<Rc<ServerCompositionRenderData>>) {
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

    fn set_offset(&self, offset: (f64, f64)) {
        self.offset.set(offset);
        // Its clip is another one with it.
        self.clip.with(|clip| clip.into_iter().for_each(|clip| clip.stamp.set(0)));
    }

    fn set_clip(&self, clip: Option<ItemClip>) {
        self.clip.set(clip.map(|clip| {
            Rc::new(ServerItemClip {
                clip,
                below: Cell::new(self.below()),
                at: Cell::new((0.0, 0.0)),
                inner: Cell::new(None),
                stamp: Cell::new(0),
            })
        }));
    }

    fn set_below(&self, below: u32) {
        self.clip.with(|clip| clip.into_iter().for_each(|clip| clip.below.set(below)));
    }

    /// The bounds of the item in the holder, as it is now: what its clip and those around it, of
    /// other items of `items`, leave of its drawing. An item that did not change since the dirty
    /// region was told of it has the bounds that were told. So has one whose drawing is disposed:
    /// its visual and the holder left the tree together, and the list of the holder is not told.
    #[inline]
    fn bounds(&self, items: &[Rc<ServerDrawItem>]) -> Option<LtrbRect> {
        if self.dirty.get() {
            return self.clipped_bounds(items);
        }
        let told = self.announced.get();
        debug_assert!(
            self.data.with(|data| data.is_some_and(|data| data.is_disposed()))
                || [told, self.clipped_bounds(items)]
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

    /// The clip of the item, if it has one, and how many of the items after it that cuts.
    #[inline]
    fn own_clip(&self) -> Option<(ItemClip, u32)> {
        self.clip.with(|clip| clip.map(|clip| (clip.clip, clip.below.get())))
    }

    pub fn data(&self) -> Option<Rc<ServerCompositionRenderData>> {
        self.data.get()
    }

    /// Where the item is in the composition visual that shows it. What is added for the clips of other items around it, in which it is placed
    /// (section 9.130), comes from the numbers of the items they cut: it is right before the clips are placed too.
    pub fn offset(&self) -> (f64, f64) {
        let offset = self.offset.get();
        let Some(holder) = self.holder.upgrade() else { return offset };
        let Some(list) = holder.content().draw_items() else { return offset };
        let (items, index) = (list.items.borrow(), self.index.get() as usize);
        if !items.get(index).is_some_and(|item| std::ptr::eq(&**item, self)) {
            return offset;
        }
        let around = items[..index].iter().enumerate().filter(|(at, item)| at + item.below() as usize >= index);
        let offsets = around.map(|(_, item)| item.offset.get()).chain([offset]);
        offsets.fold((0.0, 0.0), |(x, y), (left, top)| (x + left, y + top))
    }

    /// Where the item is in the clip around it, or in the holder.
    #[cfg(any(test, feature = "testing"))]
    pub fn place_in_clip(&self) -> (f64, f64) {
        self.offset.get()
    }

    /// Where the item is in the holder, whose items are `items`.
    #[cfg(any(test, feature = "testing"))]
    pub fn position(&self, items: &[Rc<ServerDrawItem>]) -> (f64, f64) {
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

/// What the items of a batch say of the order among them and the child visuals.
#[derive(Default)]
struct ChangedItems {
    /// The number of items before each child visual, as it was; `None` where it is the same.
    positions_before: Option<Vec<u32>>,
    /// The items of the list before that were replaced, and what is there now.
    replaced: Range<usize>,
    runs: Runs,
}

/// What changed of the order among the items of a visual and its child visuals.
#[derive(Default)]
struct Order {
    /// In the batch that is being read ([`settle_order`](ServerDrawItems::settle_order)).
    changed: Option<ChangedItems>,
    /// The child visuals that are on the other side of items since the dirty region was last told, by their numbers, and where those items are.
    passed: Vec<(u32, LtrbRect)>,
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
    /// The order among the items and the child visuals, from the first time that it changed.
    order: RefCell<Option<Box<Order>>>,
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

    /// Reads the changes of the items: what the list is made of now, the positions of the child visuals when they
    /// changed, and what changed of the items that stay.
    pub(super) fn deserialize(&self, visual: &ServerCompositionVisual, reader: &mut BatchStreamReader<'_>) {
        let compositor = visual.compositor();
        let holder = visual.weak();

        let mut new: Vec<Rc<ServerDrawItem>> = Vec::new();
        let (replaced, runs) = read_runs(reader, |reader| {
            let item = ServerDrawItem::new(&holder);
            item.read(WHOLE_ITEM, compositor.as_ref(), reader);
            new.push(item);
        });
        let (start, end) = (replaced.start, replaced.end);
        // The items that are to be placed in the clips around them, when the list is another one.
        let mut unplaced: Option<Range<usize>> = None;
        if !replaced.is_empty() || !runs.is_empty() {
            let mut items = self.items.borrow_mut();
            assert!(end <= items.len(), "a batch replaces the drawing items {replaced:?} of {}", items.len());
            let mut added = Vec::with_capacity(runs.iter().map(ItemRun::len).sum());
            // An item that is in the list before and after stays, and is drawn again only where it moved in the order, or
            // where something else of it is told below.
            let mut stays = vec![false; end - start];
            let moved = find_moved(runs.len(), |index| runs[index].kept().map(|kept| (kept.start, kept.len())));
            let mut new = new.into_iter();
            for (index, run) in runs.iter().enumerate() {
                let Some(kept) = run.kept() else {
                    added.extend(new.by_ref().take(run.len()));
                    continue;
                };
                assert!(start <= kept.start && kept.end <= end, "a batch keeps the drawing items {kept:?} of {replaced:?}");
                stays[kept.start - start..kept.end - start].fill(true);
                let kept = &items[kept];
                if moved.get(index).is_some_and(|moved| *moved) {
                    kept.iter().for_each(|item| item.touch());
                }
                added.extend_from_slice(kept);
            }
            // As many items as before: those after them stay where they are, and only what a clip among them cuts is placed again.
            let mut placed_to = usize::MAX;
            if added.len() == end - start {
                placed_to = end;
                for (index, (old, new)) in (start..).zip(items[start..end].iter().zip(&added)) {
                    placed_to = placed_to.max(index + 1 + old.below().max(new.below()) as usize);
                }
            }
            let mut removed = self.removed.borrow_mut();
            for (item, stays) in items.splice(start..end, added).zip(stays) {
                if let Some(bounds) = item.announced.get().filter(|_| !stays) {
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

        let positions_before = (reader.read::<u8>() != 0).then(|| {
            let len = reader.read::<u32>() as usize;
            let positions = (0..len).map(|_| reader.read::<u32>()).collect();
            self.child_positions.replace(positions)
        });
        let is_other = positions_before.is_some() || unplaced.is_some();
        // Where every child visual is painted after all items, before and now, none passes one.
        if is_other && !(self.child_positions.borrow().is_empty() && positions_before.as_ref().is_none_or(Vec::is_empty)) {
            let changed = ChangedItems { positions_before, replaced, runs };
            self.order.borrow_mut().get_or_insert_default().changed = Some(changed);
            if let Some(compositor) = &compositor {
                compositor.orders.items_changed(visual);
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
            let cut = item.below();
            item.read(bits, compositor.as_ref(), reader);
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

    /// Whether an item is, or was until the batch that is being read, painted after a child visual.
    pub(super) fn are_between_children(&self) -> bool {
        !self.child_positions.borrow().is_empty() || self.order.borrow().as_ref().is_some_and(|order| order.changed.is_some())
    }

    /// Settles what a batch changed of the order, when it is read to its end. `children` are the child visuals where their list was read again and is
    /// another one. Whether something is drawn again for it.
    pub(super) fn settle_order(&self, children: Option<&ChildOrder>) -> bool {
        let mut order = self.order.borrow_mut();
        if order.is_none() && (children.is_none() || self.child_positions.borrow().is_empty()) {
            return false;
        }
        let Order { changed, passed } = &mut **order.get_or_insert_default();
        if let Some(children) = children {
            // What was noted before this batch is of the numbers they had. One that left, or that moved, is drawn again itself.
            passed.retain_mut(|(child, _)| children.number_now(*child).map(|now| *child = now).is_some());
        } else if changed.is_none() {
            return false;
        }
        self.note_passed(changed.take().unwrap_or_default(), children, passed);
        !passed.is_empty()
    }

    /// Notes in `noted` which child visuals are painted on the other side of items that stay: neither of the two need have changed itself, and what both
    /// of them cover is another picture.
    fn note_passed(&self, changed: ChangedItems, children: Option<&ChildOrder>, noted: &mut Vec<(u32, LtrbRect)>) {
        let (items, positions) = (self.items.borrow(), self.child_positions.borrow());
        let ChangedItems { positions_before, replaced, runs } = changed;
        let positions_before = positions_before.as_deref().unwrap_or(&positions);
        // The child visuals that stay in the order they had have the same places in it before and now; only these are looked at.
        let numbers = |place: usize| children.map_or((place as u32, place as u32), |children| children.numbers(place));
        let position = |positions: &[u32], child: u32| positions.get(child as usize).copied().unwrap_or(u32::MAX);
        let was_at = |place: usize| position(positions_before, numbers(place).0);
        let is_at = |place: usize| position(&positions, numbers(place).1);
        let number = |place: usize| numbers(place).1;
        let children = children.map_or(positions_before.len().max(positions.len()), ChildOrder::count);
        if children == 0 {
            return;
        }
        // Few pass in one batch. Where it is more than this, all child visuals are drawn again.
        let mut left = items.len() + children;
        let mut passed: Vec<(u32, LtrbRect)> = Vec::new();
        let mut pass = |children: Range<usize>, items: &[Rc<ServerDrawItem>]| {
            let pairs = children.len() * items.len();
            let is_few = pairs <= left;
            left = left.saturating_sub(pairs);
            // An item that changed is drawn again where it was and where it is.
            let noted = items.iter().filter(|item| is_few && !item.dirty.get()).filter_map(|item| item.announced.get());
            for bounds in noted {
                for child in children.clone().map(number) {
                    match passed.last_mut().filter(|last| last.0 == child) {
                        Some(last) => last.1 = last.1.union(bounds),
                        None => passed.push((child, bounds)),
                    }
                }
            }
            is_few
        };

        // The items before the range, and those after it, which have other numbers now: a child visual passed those between its two places.
        let count = runs.iter().map(ItemRun::len).sum::<usize>();
        let end = replaced.start + count;
        let (len_before, len) = (items.len() + replaced.len() - count, items.len());
        let mut is_few = (0..children).all(|child| {
            let (was, is) = ((was_at(child) as usize).min(len_before), (is_at(child) as usize).min(len));
            let (first, other) = (was.min(replaced.start), is.min(replaced.start));
            let (last, other_last) = (was.max(replaced.end) - replaced.end + end, is.max(end));
            if first == other && last == other_last {
                return true;
            }
            pass(child..child + 1, &items[first.min(other)..first.max(other)])
                && pass(child..child + 1, &items[last.min(other_last)..last.max(other_last)])
        });
        // The items of the range that stay.
        let children_before = |position: &dyn Fn(usize) -> u32, index: usize| {
            let (mut first, mut end) = (0, children);
            while first < end {
                let middle = first.midpoint(end);
                match position(middle) as usize <= index {
                    true => first = middle + 1,
                    false => end = middle,
                }
            }
            first
        };
        let mut at = replaced.start;
        for run in &runs {
            for (index, was) in (at..).zip(run.kept().unwrap_or_default()) {
                let (was, is) = (children_before(&was_at, was), children_before(&is_at, index));
                is_few = is_few && pass(was.min(is)..was.max(is), &items[index..=index]);
            }
            at += run.len();
        }
        if is_few {
            noted.append(&mut passed);
        } else {
            noted.clear();
            noted.extend((0..children).map(|child| (number(child), LtrbRect::INFINITE)));
        }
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
    /// holder: where the removed items were, where each changed item was and is, and what an item covers of a child
    /// visual that is on its other side now. `child_bounds` says where what a child visual shows is.
    pub(super) fn drain_dirty_rects(
        &self,
        child_bounds: &dyn Fn(usize) -> Option<LtrbRect>,
        add: &mut dyn FnMut(LtrbRect),
    ) {
        for rect in self.removed.borrow_mut().drain(..) {
            add(rect);
        }
        if let Some(order) = &mut *self.order.borrow_mut() {
            for (child, items) in order.passed.drain(..) {
                if let Some(rect) = child_bounds(child as usize).and_then(|bounds| bounds.intersect_or_null(items)) {
                    add(rect);
                }
            }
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

    /// Tells `visit` each item of `range` whose bounds meet `rect`, in the space of the holder, until it says that it saw enough.
    pub(super) fn visit_in(&self, range: Range<usize>, rect: LtrbRect, visit: &mut dyn FnMut(ItemInHolder<'_>) -> bool) {
        let items = self.items.borrow();
        let meets = |bounds: Option<LtrbRect>| bounds.is_some_and(|bounds| bounds.intersects(rect));
        let (mut next, end) = (range.start, range.end.min(items.len()));
        while next < end {
            if next % (RANGE * BLOCK) == 0 && !meets(self.block_bounds(&items, next / (RANGE * BLOCK))) {
                next += RANGE * BLOCK;
                continue;
            }
            let part = next..((next / RANGE + 1) * RANGE).min(end);
            next = part.end;
            if !meets(self.range_bounds(&items, part.start / RANGE)) {
                continue;
            }
            for item in items[part].iter().filter(|item| meets(item.bounds(&items))) {
                let Some(data) = item.data.get() else { continue };
                // The clip of the item is cut by those around it.
                let has_clip = item.clip.with(|clip| clip.is_some());
                let around = if has_clip { Some(item) } else { items.get(item.scope.get() as usize) };
                let clip = around.and_then(|around| around.clip.with(|clip| clip?.inner.get()));
                let mut has_corners = false;
                let mut around = around;
                while let Some(clips) = around {
                    has_corners |= clips.clip.with(|clip| clip.is_some_and(|clip| clip.clip.corners != CornerRadius::default()));
                    around = items.get(clips.scope.get() as usize);
                }
                if !visit(ItemInHolder { data: &data, at: item.at(&items), clip, has_corners }) {
                    return;
                }
            }
        }
    }

    fn position(&self, child: usize, count: usize) -> usize {
        self.child_positions.borrow().get(child).map_or(count, |position| (*position as usize).min(count))
    }

    /// The items painted just before the child visual `child`: after the child before it.
    pub(super) fn range_before_child(&self, child: usize) -> Range<usize> {
        self.range_before_children(child..child + 1)
    }

    /// The items painted before the child visuals `children`, at least one, that follow each other: after the child before them.
    pub(super) fn range_before_children(&self, children: Range<usize>) -> Range<usize> {
        let count = self.count();
        let end = self.position(children.end - 1, count);
        let start = if children.start == 0 { 0 } else { self.position(children.start - 1, count).min(end) };
        start..end
    }

    /// The items painted after the last of the `children` child visuals.
    pub(super) fn range_after_children(&self, children: usize) -> Range<usize> {
        let count = self.count();
        let start = if children == 0 { 0 } else { self.position(children - 1, count) };
        start..count
    }

    /// Draws the items of `range` onto `canvas`, whose transform is `transform`, that of the
    /// holder: the ones that meet `clip` and the dirty region, once in each of the `places` they touch where there are any. Returns whether the transform of
    /// the canvas is another one now, how many items were replayed, and what the places cut of them (`InPlaces::draw`). `near` is a rectangle of the holder with no item outside of it that meets
    /// `clip`, where there is one.
    pub(super) fn render(
        &self,
        range: Range<usize>,
        canvas: &mut dyn IDrawingContextImpl,
        transform: Matrix,
        (clip, near): (LtrbRect, Option<LtrbRect>),
        dirty_rects: Option<&dyn IDirtyRectTracker>,
        places: Option<InPlaces<'_>>,
        mut batch_accumulator: Option<&mut super::PrimitiveBatchAccumulator>,
    ) -> (bool, u32, u32) {
        #[cfg(any(test, feature = "testing"))]
        RANGES_DRAWN.with(|ranges| ranges.set(ranges.get() + 1));
        let items = self.items.borrow();
        let meets = |bounds: LtrbRect| {
            if near.is_some_and(|near| !near.intersects(bounds)) {
                return false;
            }
            let world = bounds.transform_to_aabb(transform);
            clip.intersects(world)
                && dirty_rects.is_none_or(|dirty_rects| dirty_rects.intersects(world))
                && places.is_none_or(|places| places.places.touches(world))
        };
        let use_batches = batch_accumulator.is_some()
            && places.is_none()
            && canvas.prefers_primitive_batches()
            && canvas.as_drawing_context_impl_with_fragments().is_none();
        let mut moved = false;
        // The items whose clips are pushed now, from the outermost.
        let mut open: SmallVec<[u32; 8]> = SmallVec::new();
        let mut innermost = NO_SCOPE;
        let (mut drawn, mut cuts) = (0u32, 0u32);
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
                let Some(bounds) = item.bounds(&items).filter(|bounds| meets(*bounds)) else { continue };
                let Some(data) = item.data.get() else { continue };
                crate::perf_count!(RenderItemsDrawn);
                drawn = drawn.saturating_add(1);
                // The clip of an item that cuts others is pushed for them all.
                let clip_and_below = item.own_clip();
                let clips_others = clip_and_below.is_some_and(|(_, below)| below != 0);
                let own_clip = clip_and_below.filter(|_| !clips_others).map(|(clip, _)| clip);
                let scope = if clips_others { index as u32 } else { item.scope.get() };
                if innermost != scope {
                    if let Some(acc) = batch_accumulator.as_deref_mut().filter(|acc| !acc.is_empty()) {
                        acc.flush_to(canvas);
                    }
                    Self::change_scope(&items, &mut open, scope, canvas, transform);
                    (innermost, moved) = (scope, true);
                }
                let item_transform = item.transform(&items, transform);

                if use_batches
                    && own_clip.is_none_or(|clip| clip.corners == CornerRadius::default())
                    && !item.fragment.is_some()
                {
                    let item_clip = own_clip.map(|clip| Rect::new(0.0, 0.0, clip.size.0, clip.size.1));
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

                let draw = |canvas: &mut dyn IDrawingContextImpl| {
                    canvas.set_transform(item_transform);
                    if let Some(clip) = &own_clip {
                        push_clip(clip, canvas);
                    }
                    super::unchanged_drawings::replay(
                        item.changed.get(),
                        || data.recorded_bytes(),
                        || draw_with_fragment(&data, &item.fragment, canvas),
                    );
                    if own_clip.is_some() {
                        canvas.pop_clip();
                    }
                };
                moved = true;
                match places {
                    // Drawn in several of them, it is drawn that often.
                    Some(places) => {
                        cuts = cuts.saturating_add(places.draw(canvas, bounds.transform_to_aabb(transform), draw));
                    }
                    None => draw(canvas),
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
        (moved, drawn, cuts)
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
            if let Some((clip, _)) = item.own_clip() {
                push_clip(&clip, canvas);
            }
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
        self.order.take();
        self.ranges.borrow_mut().clear();
        self.blocks.borrow_mut().clear();
    }
}

#[cfg(test)]
mod order_tests;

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
