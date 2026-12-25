//! What moved by whole pixels under a clip that stayed where it was, as the content of a list does
//! that is scrolled (docs/porting/desktop-performance.md, section 9.152).
//!
//! The layer of the target has the pixels of such a visual already, only at another place. So the
//! layer copies them ([`IDrawingContextLayerImpl::move_pixels`]) in place of drawing them again,
//! and the dirty region gets what a copy does not show:
//!
//! * the strip that came into view,
//! * what changed below the visual, which the update pass adds at its new place,
//! * what else is seen in the rectangle, before and behind the visual: a copy moves its pixels too,
//!   so it is drawn where it is and where the copy put it. A fill of one color that reaches over
//!   the whole rectangle is the same pixels at both places and needs neither,
//! * what an application draws by itself below the visual: it is given its place in the window and
//!   may draw something else at each ([`Placed`]).
//!
//! Where that is most of the rectangle, or something is in it that may show anything (an effect, a
//! backdrop, a light, a turned transform), the visual is drawn again whole, as any other change.
//!
//! Not in the C# source, which draws the bounds of a visual that moved again.
//!
//! [`IDrawingContextLayerImpl::move_pixels`]: crate::platform::IDrawingContextLayerImpl::move_pixels

use super::ServerCompositionVisual;
use crate::media::{BoxShadows, IBrush, IPen, PenLineCap, PenLineJoin, RenderOptions, TextOptions};
use crate::platform::{IGeometryImpl, IGlyphRunImpl, LtrbPixelRect, LtrbRect, MovedPixels};
use crate::rendering::composition::drawing::{
    has_application_drawings, IRenderDataVisitor, ServerCompositionRenderData,
};
use crate::rendering::composition::server::{
    IDirtyRectCollector, ServerCompositionContainerVisual, ServerCompositionDrawListVisual,
    ServerCompositionSolidColorVisual,
};
use crate::rendering::scene3d::Scene3DSnapshot;
use crate::rendering::scene_graph::ICustomDrawOperation;
use crate::{Matrix, Point, Rect, RoundedRect, Thickness, Vector};
use smallvec::SmallVec;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// The most visuals of a frame whose pixels are copied: the largest of those that moved.
const MOST_MOVES: usize = 4;
/// How many parts of the target there are on each axis for the rectangles that changed beside the visuals that moved.
const PARTS: usize = 16;
/// The most of these rectangles that are kept one by one.
const MOST_CHANGED: usize = PARTS * PARTS;
/// The most rectangles a copy may leave to be drawn: each is a walk of the scene.
const MOST_RECTS: usize = 48;
/// The most drawings and visuals that are looked at in a rectangle, beside what moved in it.
const MOST_LOOKS: u32 = 512;
/// The most places in what moved that an application draws by itself.
const MOST_PLACED: usize = 256;
/// A longer drawing is not looked into: it counts as one thing.
const MOST_BYTES: usize = 4096;
/// How far from a whole number of pixels an edge is still at it.
const WHOLE: f64 = 1.0 / 8192.0;
/// How far from a whole number of pixels a move may be. Less than for an edge: every frame of a
/// scroll adds its own.
const WHOLE_MOVE: f64 = 1e-7;

/// What a copy has to be worth. It costs two passes of the GPU, and what a few drawings do on the
/// render thread.
#[derive(Clone, Copy)]
struct Worth {
    /// The least area of the visual, in its units.
    area: f64,
    /// How much there is to draw in the part that stays, in drawings of `BYTES_OF_A_DRAWING` bytes.
    drawings: usize,
    /// How much of its rectangle has to stay in it.
    kept: f64,
    /// How much of its rectangle may be drawn again.
    drawn: f64,
}

const WORTH: Worth = Worth { area: 128.0 * 128.0, drawings: 32, kept: 0.5, drawn: 0.75 };
const BYTES_OF_A_DRAWING: usize = 128;

#[cfg(test)]
crate::ferro_thread_local! {
    static WORTH_OF_TEST: Cell<Worth> = const { Cell::new(WORTH) };
}

/// Has the pixels of the visuals of this thread moved wherever that shows the same, worth it or not.
#[cfg(test)]
pub(crate) fn move_all_visuals(all: bool) {
    let any = Worth { area: 1.0, drawings: 0, kept: 0.0, drawn: f64::INFINITY };
    WORTH_OF_TEST.with(|worth| worth.set(if all { any } else { WORTH }));
}

fn worth() -> Worth {
    #[cfg(test)]
    return WORTH_OF_TEST.with(Cell::get);
    #[cfg(not(test))]
    WORTH
}

/// A visual whose own transform is another translation than before.
struct Noted {
    visual: *const ServerCompositionVisual,
    /// The transform before.
    from: Matrix,
    /// The area it had, in the space of its parent.
    area: f64,
}

/// A visual the update pass is in, or was in, that is to be moved.
pub(super) struct Move {
    pub(super) visual: Rc<ServerCompositionVisual>,
    by: (i32, i32),
    /// The clip around the visual, and where its drawing was and is, all in pixels of the target.
    clip: LtrbRect,
    was: LtrbRect,
    is: Option<LtrbRect>,
    /// The pixels of the rectangles that changed below it.
    changed: Cell<f64>,
}

/// The rectangles that changed beside the visuals that moved: each of them, or, where they are many, one in each part of the target that is around
/// all of those with their middle there.
#[derive(Default)]
struct Changed {
    target: LtrbRect,
    rects: Vec<LtrbRect>,
    parts: Vec<Option<LtrbRect>>,
    /// The one that was held last.
    last: Option<LtrbRect>,
}

impl Changed {
    fn add(&mut self, rect: LtrbRect) {
        // What changed at one place says so twice, where it was and where it is, and so does all that is drawn there.
        if self.last.is_some_and(|last| last.contains_rect(rect)) {
            return;
        }
        let rect = if rect.is_well_ordered() { rect } else { LtrbRect::INFINITE };
        let Some(rect) = rect.intersect_or_null(self.target) else { return };
        if self.parts.is_empty() {
            if self.rects.len() < MOST_CHANGED {
                self.last = Some(rect);
                return self.rects.push(rect);
            }
            self.parts.resize(MOST_CHANGED, None);
            let mut rects = std::mem::take(&mut self.rects);
            rects.drain(..).for_each(|rect| self.hold(rect));
            self.rects = rects;
        }
        self.hold(rect);
    }

    fn hold(&mut self, rect: LtrbRect) {
        let part = |from: f64, to: f64, start: f64, end: f64| {
            let at = ((from + to) / 2.0 - start) / (end - start);
            ((at * PARTS as f64) as usize).min(PARTS - 1)
        };
        let target = self.target;
        let row = part(rect.top, rect.bottom, target.top, target.bottom);
        let held = &mut self.parts[row * PARTS + part(rect.left, rect.right, target.left, target.right)];
        *held = Some(held.map_or(rect, |held| held.union(rect)));
        self.last = *held;
    }

    fn iter(&self) -> impl Iterator<Item = LtrbRect> + '_ {
        self.rects.iter().copied().chain(self.parts.iter().copied().flatten())
    }

    fn clear(&mut self) {
        self.rects.clear();
        self.parts.clear();
        self.last = None;
    }
}

/// What of a target moved since its last frame.
#[derive(Default)]
pub(crate) struct Moves {
    noted: RefCell<SmallVec<[Noted; MOST_MOVES]>>,
    /// What of them the update pass came to and can be moved.
    found: RefCell<Vec<Move>>,
    /// What changed beside them, while there are any.
    changed: RefCell<Changed>,
    /// What the layer is to copy before the next frame is drawn.
    ready: RefCell<Vec<MovedPixels>>,
}

impl Moves {
    /// Keeps that `visual` had the transform `from`, and has another translation now. Whether it is
    /// kept: one that is not is drawn again. `again` says that it moved before, and no update pass
    /// was since.
    fn note(&self, visual: &ServerCompositionVisual, from: Matrix, area: f64, again: bool) -> bool {
        let mut noted = self.noted.borrow_mut();
        let this: *const ServerCompositionVisual = visual;
        // The layer shows where it was before the first of its moves.
        if again {
            return noted.iter().any(|noted| noted.visual == this);
        }
        let new = Noted { visual: this, from, area };
        // One that was noted and is gone, whose place this one has.
        if let Some(gone) = noted.iter_mut().find(|noted| noted.visual == this) {
            *gone = new;
            return true;
        }
        if noted.len() < MOST_MOVES {
            noted.push(new);
            return true;
        }
        match noted.iter_mut().min_by(|one, other| one.area.total_cmp(&other.area)) {
            Some(smallest) if smallest.area < area => *smallest = new,
            _ => return false,
        }
        true
    }

    /// Whether an update pass has something to look for.
    pub(crate) fn has_noted(&self) -> bool {
        !self.noted.borrow().is_empty()
    }

    /// Whether the layer has something to copy.
    pub(crate) fn has_ready(&self) -> bool {
        !self.ready.borrow().is_empty()
    }

    /// What the layer is to copy, which the target asks for once.
    pub(crate) fn take_ready(&self) -> Vec<MovedPixels> {
        std::mem::take(&mut self.ready.borrow_mut())
    }

    /// The whole target is drawn again, or the frame was.
    pub(crate) fn forget(&self) {
        self.noted.borrow_mut().clear();
        self.ready.borrow_mut().clear();
    }

    /// An update pass begins, of what is seen in `target`.
    pub(super) fn begin_pass(&self, target: LtrbRect) {
        self.changed.borrow_mut().target = target;
    }

    /// The move of `visual`, which the update pass has come to under `world`, the transform around
    /// it, and `clip`. `None` where it is drawn again.
    pub(super) fn begin(&self, visual: &Rc<ServerCompositionVisual>, world: Matrix, clip: LtrbRect) -> Option<Move> {
        let from = self.noted.borrow().iter().find(|noted| noted.visual == Rc::as_ptr(visual))?.from;
        let to = visual.own_transform.get().unwrap_or(Matrix::IDENTITY);
        if !is_upright(world) {
            return None;
        }
        let whole = |by: f64| {
            let pixels = by.round();
            ((by - pixels).abs() <= WHOLE_MOVE && pixels.abs() < f64::from(1 << 24)).then_some(pixels as i32)
        };
        let by = (whole((to.m31 - from.m31) * world.m11)?, whole((to.m32 - from.m32) * world.m22)?);
        if by == (0, 0) {
            return None;
        }
        let was = visual.transformed_sub_tree_bounds.get()?.transform_to_aabb(world);
        let is_somewhere = was.is_well_ordered() && clip.is_well_ordered();
        is_somewhere.then(|| Move { visual: visual.clone(), by, clip, was, is: None, changed: Cell::new(0.0) })
    }

    /// The update pass is through with the visual of `moved`.
    pub(super) fn end(&self, mut moved: Move, world: Matrix) {
        moved.is = moved.visual.transformed_sub_tree_bounds.get().map(|bounds| bounds.transform_to_aabb(world));
        self.found.borrow_mut().push(moved);
    }

    /// Something changed in `rect`, a part of the target: below `moving`, or beside all that moves.
    pub(super) fn changed(&self, rect: LtrbRect, moving: Option<&Move>) {
        if let Some(moving) = moving {
            moving.changed.set(moving.changed.get() + area(rect));
            return;
        }
        self.changed.borrow_mut().add(rect);
    }

    /// The end of the update pass of `root`, whose space is that of the target under `transform`:
    /// `collector` gets what is to be drawn for each visual that moved. `is_blocked` says whether
    /// something is seen in a rectangle that may show any other pixel of the target.
    pub(in crate::rendering::composition::server) fn end_pass(
        &self,
        root: &Rc<ServerCompositionVisual>,
        transform: Matrix,
        collector: &dyn IDirtyRectCollector,
        is_blocked: &dyn Fn(LtrbRect) -> bool,
    ) {
        self.noted.borrow_mut().clear();
        let found = std::mem::take(&mut *self.found.borrow_mut());
        let mut changed = self.changed.borrow_mut();
        let areas: SmallVec<[Option<Area>; MOST_MOVES]> = found.iter().map(Area::of).collect();
        for (index, moved) in found.iter().enumerate() {
            // One that reaches into another: each is a change of the other.
            let is_apart = |area: &Area| {
                let near = area.around.inflate(Thickness::uniform(1.0));
                let mut others = found.iter().enumerate().filter(|(other, _)| *other != index);
                others.all(|(other, moved)| match areas[other] {
                    Some(other) => !other.around.intersects(near),
                    None => !moved.seen().any(|rect| rect.intersects(near)),
                })
            };
            let area = areas[index].filter(|area| is_apart(area) && !is_blocked(area.around));
            let rects = area.and_then(|area| Some((area, area.drawn_again(moved, &changed, root, transform)?)));
            match rects {
                Some((area, rects)) => {
                    rects.into_iter().for_each(|rect| collector.add_rect(rect));
                    self.ready.borrow_mut().push(MovedPixels { area: area.pixels, by: moved.by });
                }
                // As a visual that is dirty for render.
                None => moved.seen().for_each(|rect| collector.add_rect(rect)),
            }
        }
        changed.clear();
    }
}

impl Move {
    /// Where the visual was seen, and where it is.
    fn seen(&self) -> impl Iterator<Item = LtrbRect> + '_ {
        // One that is nowhere in particular is all over its clip.
        let seen = |rect: LtrbRect| match rect.is_well_ordered() {
            true => rect.intersect_or_null(self.clip),
            false => Some(self.clip),
        };
        [Some(self.was), self.is].into_iter().flatten().filter_map(seen)
    }
}

/// The rectangle whose pixels a move copies inside of it.
#[derive(Clone, Copy)]
struct Area {
    pixels: LtrbPixelRect,
    /// The same, whole pixels.
    inside: LtrbRect,
    /// The rectangle with the pixels an edge of the clip goes through.
    around: LtrbRect,
    by: (f64, f64),
    /// The part of it that has its pixels from inside of it.
    kept: LtrbRect,
}

impl Area {
    /// The rectangle for `moved`: where its drawing was or is, inside of the clip. `None` when less
    /// of it stays than a copy is worth.
    fn of(moved: &Move) -> Option<Area> {
        // Two pixels more, where the clip has them: a soft edge that reaches out moves as well.
        let is = moved.is.filter(LtrbRect::is_well_ordered)?;
        let hull = moved.was.union(is).inflate(Thickness::uniform(2.0));
        let seen = hull.intersect_or_null(moved.clip)?;
        let pixels = LtrbPixelRect::new(
            (seen.left - WHOLE).ceil() as i32,
            (seen.top - WHOLE).ceil() as i32,
            (seen.right + WHOLE).floor() as i32,
            (seen.bottom + WHOLE).floor() as i32,
        );
        if pixels.left >= pixels.right || pixels.top >= pixels.bottom {
            return None;
        }
        let inside = pixels.to_ltrb_rect_unscaled();
        let by = (f64::from(moved.by.0), f64::from(moved.by.1));
        let kept = inside.intersect_or_null(moved_by(inside, by))?;
        let around = outwards(seen);
        (area(kept) >= worth().kept * area(inside)).then_some(Area { pixels, inside, around, by, kept })
    }

    /// What has to be drawn when the pixels of `moved` are copied, with what `changed` beside it.
    /// `None` when the copy is not worth it, or does not show the same.
    fn drawn_again(
        self,
        moved: &Move,
        changed: &Changed,
        root: &Rc<ServerCompositionVisual>,
        transform: Matrix,
    ) -> Option<SmallVec<[LtrbRect; 16]>> {
        let (worth, most) = (worth(), worth().drawn * area(self.inside));
        if moved.changed.get() > most {
            return None;
        }
        let mut look = Look { area: self, rects: SmallVec::new(), looks: MOST_LOOKS, left: most - moved.changed.get() };
        // What came into view, and the edges of the clip that are no edges of pixels.
        look.rects.extend(without(self.inside, moved_by(self.inside, self.by)));
        look.rects.extend(without(self.around, self.inside));
        look.left -= look.rects.iter().map(|rect| area(*rect)).sum::<f64>();
        for rect in changed.iter().filter_map(|rect| rect.intersect_or_null(self.inside)) {
            look.add(moved_by(rect, self.by));
            if !look.is_near() {
                return None;
            }
        }
        if !look.around(&moved.visual, root, transform) || !look.below(&moved.visual, root, transform) {
            return None;
        }
        let drawn = moved.changed.get() + look.rects.iter().map(|rect| area(*rect)).sum::<f64>();
        if drawn > most {
            return None;
        }
        let least = worth.drawings;
        (drawings_in(&moved.visual, root, transform, self.kept, least) >= least).then_some(look.rects)
    }
}

/// Looks for what is seen in the rectangle of a move and does not move.
struct Look {
    area: Area,
    /// What is to be drawn again.
    rects: SmallVec<[LtrbRect; 16]>,
    /// How many more drawings and visuals are looked at.
    looks: u32,
    /// How many more pixels may be drawn again: with none left the copy is not worth it, whatever else is there.
    left: f64,
}

impl Look {
    /// `rect` is drawn again. Where there are many already, it is one with the rectangle that grows least by it.
    fn add(&mut self, rect: LtrbRect) {
        let Some(rect) = rect.intersect_or_null(self.area.kept) else { return };
        if self.rects.iter().any(|held| held.contains_rect(rect)) {
            return;
        }
        if self.rects.len() < MOST_RECTS {
            self.left -= area(rect);
            return self.rects.push(rect);
        }
        let grows = |other: &LtrbRect| area(other.union(rect)) - area(*other);
        if let Some(least) = self.rects.iter_mut().min_by(|one, other| grows(one).total_cmp(&grows(other))) {
            self.left -= grows(least);
            *least = least.union(rect);
        }
    }

    /// The pixels something in `rect` may be seen in when it is drawn in `clip`: its edges reach out of it by a pixel, but not out of
    /// the clip.
    fn seen(rect: LtrbRect, clip: LtrbRect) -> LtrbRect {
        rect.inflate(Thickness::uniform(1.0)).intersect_or_empty(outwards(clip))
    }

    /// Whether something that is drawn in `rect` and `clip` is seen in the rectangle.
    fn meets(&self, rect: LtrbRect, clip: LtrbRect) -> bool {
        // Most of what is asked for is not near, and the clip is not needed for that.
        rect.inflate(Thickness::uniform(1.0)).intersects(self.area.inside) && Self::seen(rect, clip).intersects(self.area.inside)
    }

    /// Something in `rect` that is another thing at each place: it is drawn where it is, and where
    /// the copy puts it.
    fn uneven(&mut self, rect: LtrbRect) {
        let rect = outwards(rect);
        let Some(rect) = rect.intersect_or_null(self.area.inside) else { return };
        let moved = moved_by(rect, self.area.by);
        if area(rect.union(moved)) <= area(rect) + area(moved) {
            self.add(rect.union(moved));
        } else {
            self.add(rect);
            self.add(moved);
        }
    }

    /// The same for something whose edges may reach out of `rect`, drawn in `clip`.
    fn uneven_and_around(&mut self, rect: LtrbRect, clip: LtrbRect) {
        self.uneven(Self::seen(rect, clip));
    }

    /// One color in all of `rect`: only where the copy puts it and it is not, and where it is and
    /// the copy does not put it, is something else.
    fn even(&mut self, rect: LtrbRect) {
        if rect.is_zero_size() {
            return;
        }
        let moved = moved_by(rect, self.area.by);
        for part in without(rect, moved).into_iter().chain(without(moved, rect)) {
            if part.right - part.left > WHOLE && part.bottom - part.top > WHOLE {
                self.add(outwards(part));
            }
        }
    }

    /// Looks at all that is not below `moved`, from `root`, the root of its tree. `false` when
    /// something is there that says no more than that it is there.
    fn around(&mut self, moved: &Rc<ServerCompositionVisual>, root: &Rc<ServerCompositionVisual>, transform: Matrix) -> bool {
        let mut path: SmallVec<[Rc<ServerCompositionVisual>; 32]> = SmallVec::new();
        let mut at = moved.clone();
        while let Some(parent) = at.parent() {
            path.push(std::mem::replace(&mut at, parent));
        }
        if !Rc::ptr_eq(&at, root) {
            return false;
        }
        let mut world = transform;
        for child in path.into_iter().rev() {
            world = in_world(&at, world);
            if !is_plain(&at, world) || !self.look_at(&at, world, LtrbRect::INFINITE, Some(&child)) {
                return false;
            }
            at = child;
        }
        true
    }

    /// Adds what an application draws by itself below `moved`, at its new place. `false` when that
    /// is in too many places.
    fn below(&mut self, moved: &Rc<ServerCompositionVisual>, root: &Rc<ServerCompositionVisual>, transform: Matrix) -> bool {
        if !has_application_drawings() {
            return true;
        }
        let mut placed = Placed { kept: self.area.kept, rects: SmallVec::new() };
        placed.find(moved, world_of(moved, root, transform), LtrbRect::INFINITE);
        if placed.rects.len() > MOST_PLACED {
            return false;
        }
        placed.rects.iter().for_each(|rect| self.add(outwards(*rect)));
        true
    }

    /// Looks at what `visual`, whose space is that of the target under `world`, draws itself and at
    /// its child visuals, but for `except`. `false` when there is too much to look at.
    fn look_at(
        &mut self,
        visual: &ServerCompositionVisual,
        world: Matrix,
        clip: LtrbRect,
        except: Option<&Rc<ServerCompositionVisual>>,
    ) -> bool {
        let content = visual.content.as_any();
        if let Some(list) = content.downcast_ref::<ServerCompositionDrawListVisual>() {
            if let Some(commands) = list.render_commands() {
                self.look_at_drawing(&commands, world, clip, false);
            }
            if let Some(items) = list.draw_items() {
                let near = in_space_of(self.area.inside.inflate(Thickness::uniform(1.0)), world);
                items.visit_in(0..items.count(), near, &mut |item| {
                    let clip = match item.clip {
                        Some(cut) => clip.intersect_or_empty(cut.transform_to_aabb(world)),
                        None => clip,
                    };
                    let at = Matrix::create_translation(item.at.0, item.at.1) * world;
                    self.look_at_drawing(item.data, at, clip, item.has_corners);
                    self.is_near()
                });
            }
        } else if content.is::<ServerCompositionSolidColorVisual>() {
            let size = visual.size();
            let rect = LtrbRect::new(0.0, 0.0, size.x, size.y).transform_to_aabb(world);
            self.even(rect.intersect_or_empty(clip));
        }
        let Some(children) = visual.children() else { return self.is_near() };
        let near = in_space_of(self.area.inside.inflate(Thickness::uniform(1.0)), world);
        let (list, mut next) = (children.list(), 0);
        while self.is_near() {
            next = children.next_child_in_rects(next, &[near], near);
            let Some(child) = list.get(next) else { return true };
            next += 1;
            if except.is_some_and(|except| Rc::ptr_eq(except, child)) {
                continue;
            }
            let Some(bounds) = child.transformed_sub_tree_bounds.get() else { continue };
            let bounds = bounds.transform_to_aabb(world);
            if !bounds.is_well_ordered() {
                // It may be anywhere.
                self.uneven(self.area.inside);
                continue;
            }
            let bounds = bounds.intersect_or_empty(clip);
            if !self.meets(bounds, clip) {
                continue;
            }
            self.looks -= 1;
            let in_child = in_world(child, world);
            if is_plain(child, in_child) {
                let clip = match child.own_clip_rect.get() {
                    Some(own) => clip.intersect_or_empty(own.transform_to_aabb(in_child)),
                    None => clip,
                };
                self.look_at(child, in_child, clip, None);
            } else {
                self.uneven_and_around(bounds, clip);
            }
        }
        false
    }

    /// Whether there is room for another look, and a reason.
    fn is_near(&self) -> bool {
        self.looks != 0 && self.left >= 0.0
    }

    /// Looks at `commands`, drawn under `world` in `clip`, which has corners when `has_corners`.
    fn look_at_drawing(&mut self, commands: &ServerCompositionRenderData, world: Matrix, clip: LtrbRect, has_corners: bool) {
        self.looks = self.looks.saturating_sub(1);
        let Some(bounds) = commands.bounds() else { return };
        let bounds = bounds.transform_to_aabb(world);
        if !bounds.is_well_ordered() {
            return self.uneven(self.area.inside);
        }
        let bounds = bounds.intersect_or_empty(clip);
        if bounds.is_zero_size() || !self.meets(bounds, clip) {
            return;
        }
        if has_corners || commands.recorded_bytes() > MOST_BYTES {
            return self.uneven_and_around(bounds, clip);
        }
        let (before, left) = (self.rects.len(), self.left);
        let mut drawing = Drawing { look: self, world, clip, is_unknown: false };
        commands.with_stream(|stream| stream.visit(&mut drawing));
        if drawing.is_unknown {
            self.rects.truncate(before);
            self.left = left;
            self.uneven_and_around(bounds, clip);
        }
    }
}

/// Finds what of a visual that moved may be another drawing at its new place: what an application
/// draws by itself (a custom drawing operation or a custom visual), which is given the transform of
/// the window, and what may show such a drawing in its place, as a brush or a visual does that
/// draws other visuals. All other drawings know the space of their visual only.
struct Placed {
    kept: LtrbRect,
    rects: SmallVec<[LtrbRect; 16]>,
}

impl Placed {
    /// Looks at what `visual`, whose space is that of the target under `world`, draws in `clip`,
    /// and at what is below it.
    fn find(&mut self, visual: &ServerCompositionVisual, world: Matrix, clip: LtrbRect) {
        let first = self.rects.len();
        let around = clip;
        let clip = match visual.own_clip_rect.get() {
            Some(own) => clip.intersect_or_empty(own.transform_to_aabb(world)),
            None => clip,
        };
        let near = near_in(self.kept, world);
        let content = visual.content.as_any();
        if let Some(list) = content.downcast_ref::<ServerCompositionDrawListVisual>() {
            if let Some(commands) = list.render_commands().filter(|commands| commands.has_application_drawing()) {
                self.add(commands.bounds(), world, clip);
            }
            if let Some(items) = list.draw_items() {
                items.visit_in(0..items.count(), near, &mut |item| {
                    if item.data.has_application_drawing() {
                        let clip = match item.clip {
                            Some(cut) => clip.intersect_or_empty(cut.transform_to_aabb(world)),
                            None => clip,
                        };
                        self.add(item.data.bounds(), Matrix::create_translation(item.at.0, item.at.1) * world, clip);
                    }
                    self.rects.len() <= MOST_PLACED
                });
            }
        } else if !content.is::<ServerCompositionContainerVisual>() && !content.is::<ServerCompositionSolidColorVisual>() {
            self.add(visual.own_content_bounds.get(), world, clip);
        }
        if let Some(children) = visual.children() {
            let (list, mut next) = (children.list(), 0);
            while self.rects.len() <= MOST_PLACED {
                next = children.next_child_in_rects(next, &[near], near);
                let Some(child) = list.get(next) else { break };
                next += 1;
                if child.transformed_sub_tree_bounds.get().is_some_and(|bounds| bounds.intersects(near)) {
                    self.find(child, in_world(child, world), clip);
                }
            }
        }
        // What is made of all that is drawn below it is another picture with one of its parts.
        if self.rects.len() > first && !has_no_layer(visual) {
            self.rects.truncate(first);
            self.add(visual.sub_tree_bounds.get(), world, around);
        }
    }

    fn add(&mut self, bounds: Option<LtrbRect>, world: Matrix, clip: LtrbRect) {
        let Some(bounds) = bounds.map(|bounds| bounds.transform_to_aabb(world)) else { return };
        // One that is nowhere in particular may be anywhere.
        let bounds = if bounds.is_well_ordered() { bounds.intersect_or_empty(clip) } else { self.kept };
        self.rects.extend(bounds.intersect_or_null(self.kept));
    }
}

/// Visits the commands of a drawing for a [`Look`].
struct Drawing<'a> {
    look: &'a mut Look,
    world: Matrix,
    clip: LtrbRect,
    /// Whether a command does not say what it does to the others.
    is_unknown: bool,
}

impl Drawing<'_> {
    fn place(&mut self, rect: Rect) -> LtrbRect {
        // A rectangle without an end is none that can be compared.
        self.is_unknown |= ![rect.x, rect.y, rect.width, rect.height].into_iter().all(f64::is_finite);
        LtrbRect::from_rect(rect).transform_to_aabb(self.world).intersect_or_empty(self.clip)
    }

    fn uneven(&mut self, rect: Rect) {
        let rect = self.place(rect);
        if !rect.is_zero_size() && self.look.meets(rect, self.clip) {
            self.look.uneven_and_around(rect, self.clip);
        }
    }

    /// The part of `outer` that is not in `inner`, each side of one color when `is_even`.
    fn ring(&mut self, outer: Rect, inner: Rect, is_even: bool) {
        for side in without(LtrbRect::from_rect(outer), LtrbRect::from_rect(inner)) {
            if is_even {
                let side = self.place(side.to_rect());
                self.look.even(side);
            } else {
                self.uneven(side.to_rect());
            }
        }
    }

    /// The corners of `rect`, each as large as its radius and `more`.
    fn corners(&mut self, rect: &RoundedRect, outer: Rect, more: f64) {
        let (right, bottom) = (outer.x + outer.width, outer.y + outer.height);
        for (radius, is_right, is_bottom) in [
            (rect.radii_top_left, false, false),
            (rect.radii_top_right, true, false),
            (rect.radii_bottom_left, false, true),
            (rect.radii_bottom_right, true, true),
        ] {
            let size = Vector::new(radius.x + more, radius.y + more);
            if size.x > 0.0 && size.y > 0.0 {
                let x = if is_right { right - size.x } else { outer.x };
                let y = if is_bottom { bottom - size.y } else { outer.y };
                self.uneven(Rect::new(x, y, size.x, size.y));
            }
        }
    }

    fn scope(&self) -> (Matrix, LtrbRect) {
        (self.world, self.clip)
    }

    fn unknown_scope(&mut self) -> (Matrix, LtrbRect) {
        self.is_unknown = true;
        self.scope()
    }
}

fn is_solid(brush: Option<&dyn IBrush>) -> bool {
    brush.is_some_and(|brush| brush.as_solid_color_brush().is_some())
}

/// Whether a stroke of `pen` is one color from end to end.
fn is_solid_pen(pen: &dyn IPen) -> bool {
    let is_dashed = pen.dash_style().and_then(|style| style.dashes()).is_some_and(|dashes| !dashes.is_empty());
    is_solid(pen.brush().as_deref()) && !is_dashed
}

impl IRenderDataVisitor for Drawing<'_> {
    type Scope = (Matrix, LtrbRect);

    fn stop_visiting(&self) -> bool {
        self.is_unknown
    }

    fn on_draw_line(&mut self, server_pen: Option<&dyn IPen>, _client_pen: Option<&dyn IPen>, p1: Point, p2: Point) {
        let Some(pen) = server_pen else { return };
        let half = pen.thickness() / 2.0;
        let line = Rect::new(p1.x.min(p2.x), p1.y.min(p2.y), (p1.x - p2.x).abs(), (p1.y - p2.y).abs());
        let is_straight = p1.x == p2.x || p1.y == p2.y;
        if is_straight && is_solid_pen(pen) && pen.line_cap() == PenLineCap::Flat {
            let (x, y) = if p1.x == p2.x { (half, 0.0) } else { (0.0, half) };
            let line = self.place(Rect::new(line.x - x, line.y - y, line.width + 2.0 * x, line.height + 2.0 * y));
            return self.look.even(line);
        }
        self.uneven(line.inflate(pen.thickness()));
    }

    fn on_draw_rectangle(
        &mut self,
        server_brush: Option<&dyn IBrush>,
        server_pen: Option<&dyn IPen>,
        _client_pen: Option<&dyn IPen>,
        rect: RoundedRect,
        box_shadows: &BoxShadows,
    ) {
        let bounds = rect.rect;
        let has_corners = rect.is_rounded();
        if box_shadows.count() > 0 {
            let radius = [rect.radii_top_left, rect.radii_top_right, rect.radii_bottom_left, rect.radii_bottom_right]
                .iter()
                .fold(0.0, |most: f64, radius| most.max(radius.x).max(radius.y));
            // A shadow is not drawn in the rectangle it is of, but for one that is inside of it.
            let inner = if box_shadows.has_inset_shadows() { Rect::default() } else { bounds.deflate(radius) };
            self.ring(box_shadows.transform_bounds(bounds), inner, false);
        }
        if server_brush.is_some() {
            if is_solid(server_brush) {
                let place = self.place(bounds);
                self.look.even(place);
                if has_corners {
                    self.corners(&rect, bounds, 0.0);
                }
            } else {
                self.uneven(bounds);
            }
        }
        let Some(pen) = server_pen else { return };
        let half = pen.thickness() / 2.0;
        let (outer, inner) = (bounds.inflate(half), bounds.deflate(half));
        let is_solid = is_solid_pen(pen);
        self.ring(outer, inner, is_solid);
        if is_solid && (has_corners || pen.line_join() != PenLineJoin::Miter) {
            self.corners(&rect, outer, pen.thickness());
        }
    }

    fn on_draw_ellipse(
        &mut self,
        _server_brush: Option<&dyn IBrush>,
        server_pen: Option<&dyn IPen>,
        _client_pen: Option<&dyn IPen>,
        rect: Rect,
    ) {
        self.uneven(rect.inflate(server_pen.map_or(0.0, |pen| pen.thickness())));
    }

    fn on_draw_geometry(
        &mut self,
        _server_brush: Option<&dyn IBrush>,
        server_pen: Option<&dyn IPen>,
        _client_pen: Option<&dyn IPen>,
        geometry: Option<&Arc<dyn IGeometryImpl>>,
    ) {
        if let Some(geometry) = geometry {
            self.uneven(geometry.get_render_bounds(server_pen));
        }
    }

    fn on_draw_glyph_run(&mut self, _server_brush: Option<&dyn IBrush>, glyph_run: Option<&Arc<dyn IGlyphRunImpl>>) {
        if let Some(glyph_run) = glyph_run {
            self.uneven(glyph_run.bounds());
        }
    }

    fn on_draw_bitmap(
        &mut self,
        _bitmap: Option<&Arc<crate::platform::SharedBitmapImpl>>,
        _opacity: f64,
        _source_rect: Rect,
        dest_rect: Rect,
    ) {
        self.uneven(dest_rect);
    }

    fn on_draw_custom(&mut self, operation: Option<&Arc<dyn ICustomDrawOperation>>) {
        if let Some(operation) = operation {
            self.uneven(operation.bounds());
        }
    }

    fn on_draw_scene_3d(&mut self, _scene: Option<&Arc<Scene3DSnapshot>>, bounds: Rect) {
        self.uneven(bounds);
    }

    fn on_push_clip(&mut self, clip: RoundedRect) -> Self::Scope {
        if clip.is_rounded() {
            return self.unknown_scope();
        }
        let scope = self.scope();
        self.clip = self.place(clip.rect);
        scope
    }

    fn on_push_geometry_clip(&mut self, _geometry: Option<&Arc<dyn IGeometryImpl>>) -> Self::Scope {
        self.unknown_scope()
    }

    fn on_push_opacity(&mut self, _opacity: f64) -> Self::Scope {
        self.scope()
    }

    fn on_push_opacity_mask(&mut self, _brush: Option<&dyn IBrush>, _bounds: Rect) -> Self::Scope {
        self.unknown_scope()
    }

    fn on_push_transform(&mut self, matrix: Matrix) -> Self::Scope {
        let scope = self.scope();
        self.world = matrix * self.world;
        self.is_unknown |= !is_upright(self.world);
        scope
    }

    fn on_push_render_options(&mut self, _options: RenderOptions) -> Self::Scope {
        self.scope()
    }

    fn on_push_text_options(&mut self, _options: TextOptions) -> Self::Scope {
        self.scope()
    }

    fn on_push_effect(&mut self, _effect: Option<&Arc<dyn crate::media::IImmutableEffect>>, _bounds: Rect) -> Self::Scope {
        self.unknown_scope()
    }

    fn on_push_compositing_layer(
        &mut self,
        _blend: crate::media::imaging::BitmapBlendingMode,
        _opacity: f64,
        _bounds: Rect,
    ) -> Self::Scope {
        self.unknown_scope()
    }

    fn on_pop(&mut self, (world, clip): Self::Scope) {
        (self.world, self.clip) = (world, clip);
    }
}

/// Whether what `visual` draws, and what is below it, is seen as it is drawn: with no more than a
/// transform that scales and moves, a rectangle for a clip and an opacity.
fn is_plain(visual: &ServerCompositionVisual, world: Matrix) -> bool {
    let content = visual.content.as_any();
    is_upright(world)
        && (content.is::<ServerCompositionDrawListVisual>()
            || content.is::<ServerCompositionContainerVisual>()
            || content.is::<ServerCompositionSolidColorVisual>())
        && has_no_layer(visual)
        && visual.clip().is_none()
        && visual.composition_clip().is_none()
        && visual.adorned_visual().is_none()
        && visual.parent_for_transform().is_none()
}

/// Whether nothing is made of all that `visual` and what is below it draw together, but for an
/// opacity.
fn has_no_layer(visual: &ServerCompositionVisual) -> bool {
    !visual.content.has_effect(visual)
        && visual.content.sub_tree_bounds_padding(visual).is_none()
        && visual.opacity_mask_brush().is_none()
        && visual.backdrop_effect().is_none()
        && visual.cache().is_none()
}

/// How many drawings of `visual` and what is below it are in `kept`, counted up to `most`.
fn drawings_in(
    visual: &Rc<ServerCompositionVisual>,
    root: &Rc<ServerCompositionVisual>,
    transform: Matrix,
    kept: LtrbRect,
    most: usize,
) -> usize {
    fn count(visual: &ServerCompositionVisual, world: Matrix, kept: LtrbRect, left: &mut usize) {
        let mut found = |commands: &ServerCompositionRenderData| {
            *left = left.saturating_sub(1 + commands.recorded_bytes() / BYTES_OF_A_DRAWING);
            *left != 0
        };
        let near = near_in(kept, world);
        if let Some(list) = visual.content.as_any().downcast_ref::<ServerCompositionDrawListVisual>() {
            if list.render_commands().is_some_and(|commands| !found(&commands)) {
                return;
            }
            if let Some(items) = list.draw_items() {
                items.visit_in(0..items.count(), near, &mut |item| found(item.data));
            }
        } else if visual.own_content_bounds.get().is_some() {
            *left = left.saturating_sub(1);
        }
        let Some(children) = visual.children() else { return };
        let (list, mut next) = (children.list(), 0);
        while *left != 0 {
            next = children.next_child_in_rects(next, &[near], near);
            let Some(child) = list.get(next) else { return };
            next += 1;
            if child.transformed_sub_tree_bounds.get().is_some_and(|bounds| bounds.intersects(near)) {
                count(child, in_world(child, world), kept, left);
            }
        }
    }
    let mut left = most;
    if left != 0 {
        count(visual, world_of(visual, root, transform), kept, &mut left);
    }
    most - left
}

/// The transform of the space of `visual`, which is in one with the transform `world`.
fn in_world(visual: &ServerCompositionVisual, world: Matrix) -> Matrix {
    visual.own_transform.get().map_or(world, |own| own * world)
}

/// The transform of the space of `visual`, a visual below `root`, whose space is in one with `transform`.
fn world_of(visual: &Rc<ServerCompositionVisual>, root: &Rc<ServerCompositionVisual>, transform: Matrix) -> Matrix {
    let below = ServerCompositionVisual::compute_transform_from_ancestor(visual, root);
    below.unwrap_or(Matrix::IDENTITY) * in_world(root, transform)
}

/// `kept`, a part of the target, in a space that is that of the target under `world`: all of that
/// space where that is no rectangle.
fn near_in(kept: LtrbRect, world: Matrix) -> LtrbRect {
    if is_upright(world) { in_space_of(kept, world) } else { LtrbRect::INFINITE }
}

/// Whether `transform` scales and moves, and no more.
fn is_upright(transform: Matrix) -> bool {
    let scales = transform.m11 * transform.m22;
    transform.m12 == 0.0
        && transform.m21 == 0.0
        && !transform.contains_perspective()
        && scales != 0.0
        && (scales + transform.m31 + transform.m32).is_finite()
}

/// `rect` of the target in a space that is that of the target under `world`, which is upright.
fn in_space_of(rect: LtrbRect, world: Matrix) -> LtrbRect {
    let across = |x: f64| (x - world.m31) / world.m11;
    let down = |y: f64| (y - world.m32) / world.m22;
    let ((left, right), (top, bottom)) = ((across(rect.left), across(rect.right)), (down(rect.top), down(rect.bottom)));
    LtrbRect::new(left.min(right), top.min(bottom), left.max(right), top.max(bottom))
}

fn moved_by(rect: LtrbRect, (x, y): (f64, f64)) -> LtrbRect {
    LtrbRect::new(rect.left + x, rect.top + y, rect.right + x, rect.bottom + y)
}

fn area(rect: LtrbRect) -> f64 {
    rect.width().max(0.0) * rect.height().max(0.0)
}

/// `rect` with all the pixels its edges go through.
fn outwards(rect: LtrbRect) -> LtrbRect {
    LtrbRect::new(
        (rect.left + WHOLE).floor(),
        (rect.top + WHOLE).floor(),
        (rect.right - WHOLE).ceil(),
        (rect.bottom - WHOLE).ceil(),
    )
}

/// The parts of `rect` that are not in `other`: above it, below it, left and right of it.
fn without(rect: LtrbRect, other: LtrbRect) -> SmallVec<[LtrbRect; 4]> {
    let Some(inner) = rect.intersect_or_null(other) else { return SmallVec::from_iter([rect]) };
    [
        LtrbRect::new(rect.left, rect.top, rect.right, inner.top),
        LtrbRect::new(rect.left, inner.bottom, rect.right, rect.bottom),
        LtrbRect::new(rect.left, inner.top, inner.left, inner.bottom),
        LtrbRect::new(inner.right, inner.top, rect.right, inner.bottom),
    ]
    .into_iter()
    .filter(|part| part.left < part.right && part.top < part.bottom)
    .collect()
}

impl ServerCompositionVisual {
    /// The own transform of the visual is another one than `before`, and nothing else of it
    /// changed: whether that is a move that may be copied, which the update pass finds out.
    fn note_move(&self, before: Option<Matrix>) -> bool {
        let (before, now) = (before.unwrap_or(Matrix::IDENTITY), self.own_transform.get().unwrap_or(Matrix::IDENTITY));
        if (Matrix { m31: now.m31, m32: now.m32, ..before }) != now || self.is_dirty_for_render.get() {
            return false;
        }
        let Some(bounds) = self.transformed_sub_tree_bounds.get() else { return false };
        let area = area(bounds);
        if area < worth().area {
            return false;
        }
        has_no_layer(self)
            && self.adorned_visual().is_none()
            && self.parent_for_transform().is_none()
            && !self.content.has_update_pass_content_bounds()
            && self.root().is_some_and(|root| {
                root.can_move_pixels() && root.moves().note(self, before, area, self.has_moved_only())
            })
    }

    /// The own transform of the visual was `before` and is another one now: whether what it shows
    /// may be moved in the layer for it, and is not dirty for render. `is_drawn_again` says whether
    /// it is for another reason.
    pub(super) fn transform_changed(&self, before: Option<Matrix>, is_drawn_again: bool) -> bool {
        !is_drawn_again && self.note_move(before)
    }

    /// Tells the visuals above of a visual that moved, as of one that is dirty for render, which it
    /// is not until the update pass finds that its pixels cannot be moved.
    pub(super) fn propagate_move(&self, has_extra_dirty_rect: bool) {
        let has_extra_dirty_rect = has_extra_dirty_rect || self.needs_to_add_extra_dirty_rect_to_dirty_region.get();
        self.propagate_flags(true, true, false);
        self.is_dirty_for_render.set(false);
        self.needs_to_add_extra_dirty_rect_to_dirty_region.set(has_extra_dirty_rect);
        self.set_has_moved_only(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> LtrbRect {
        LtrbPixelRect::new(left, top, right, bottom).to_ltrb_rect_unscaled()
    }

    fn look(inside: LtrbRect, by: (f64, f64)) -> Look {
        let kept = inside.intersect_or_empty(moved_by(inside, by));
        let pixels = LtrbPixelRect::from_rect_unscaled(inside);
        Look { area: Area { pixels, inside, around: inside, by, kept }, rects: SmallVec::new(), looks: MOST_LOOKS, left: f64::MAX }
    }

    /// What is held already is not held twice, and the look ends when more is drawn again than the copy is worth.
    #[test]
    fn a_look_ends_when_too_much_is_drawn_again() {
        let mut look = look(rect(0, 0, 1000, 1000), (0.0, 0.0));
        look.left = 10_000.0;
        look.add(rect(0, 0, 100, 90));
        look.add(rect(10, 10, 20, 20));
        assert_eq!((look.rects.len(), look.left), (1, 1000.0));
        assert!(look.is_near());
        look.add(rect(200, 0, 300, 11));
        assert!(!look.is_near());

        let mut changed = Changed { target: rect(0, 0, 1600, 1600), ..Default::default() };
        [rect(0, 0, 40, 40), rect(0, 0, 40, 40), rect(5, 5, 20, 20), rect(30, 30, 50, 50)].into_iter().for_each(|rect| changed.add(rect));
        assert_eq!(changed.iter().collect::<Vec<_>>(), [rect(0, 0, 40, 40), rect(30, 30, 50, 50)]);
    }

    /// The parts have the pixels of the one that the other has not, each once.
    #[test]
    fn the_parts_of_a_rectangle_without_another_do_not_overlap() {
        let one = rect(2, 3, 9, 11);
        for other in [rect(0, 0, 5, 5), rect(4, 5, 6, 7), rect(2, 6, 9, 20), rect(0, 0, 20, 20), rect(12, 3, 15, 11)] {
            let parts = without(one, other);
            for (x, y) in (0..15).flat_map(|x| (0..15).map(move |y| (f64::from(x) + 0.5, f64::from(y) + 0.5))) {
                let count = parts.iter().filter(|part| part.contains(x, y)).count();
                assert_eq!(count, usize::from(one.contains(x, y) && !other.contains(x, y)), "{x}, {y} without {other}");
            }
        }
    }

    /// A fill that reaches over the way of the move is the same after it. One that ends in it is not at its ends.
    #[test]
    fn a_fill_is_drawn_again_only_where_the_copy_puts_another_color() {
        let inside = rect(10, 10, 110, 110);
        for over in [rect(0, 0, 200, 200), inside, rect(20, 10, 30, 110), rect(100, 0, 105, 300)] {
            let mut look = look(inside, (0.0, 8.0));
            look.even(over);
            assert_eq!(&look.rects[..], &[], "{over}");
        }
        let mut look = look(inside, (0.0, 8.0));
        look.even(rect(10, 40, 110, 60));
        assert_eq!(&look.rects[..], &[rect(10, 40, 110, 48), rect(10, 60, 110, 68)]);
    }

    /// What is another thing at each place is drawn where it is and where it was copied to, but not in the strip that is drawn anyway.
    #[test]
    fn what_stays_is_drawn_where_it_is_and_where_the_copy_puts_it() {
        let inside = rect(10, 10, 110, 110);
        let mut near = look(inside, (0.0, 8.0));
        near.uneven(rect(100, 10, 120, 110));
        assert_eq!(&near.rects[..], &[rect(100, 18, 110, 110)]);
        let mut far = look(inside, (0.0, 40.0));
        far.uneven(rect(20, 50, 30, 60));
        assert_eq!(&far.rects[..], &[rect(20, 50, 30, 60), rect(20, 90, 30, 100)]);
        let mut beside = look(inside, (0.0, 8.0));
        beside.uneven(rect(110, 10, 120, 110));
        assert_eq!(&beside.rects[..], &[]);
    }

    /// Many rectangles that changed are one in each part of the target, whatever the order they come in.
    #[test]
    fn many_changes_are_held_by_one_rectangle_in_each_part() {
        let mut changed = Changed { target: rect(0, 0, 1600, 1600), ..Default::default() };
        // At the left and at the right edge in turn.
        let all: Vec<LtrbRect> = (0..800)
            .map(|index| {
                let (x, y) = (index % 2 * 1580 + index % 5 * 2, index / 2 * 4);
                rect(x, y, x + 3, y + 3)
            })
            .collect();
        for (count, one) in all.iter().enumerate() {
            changed.add(*one);
            assert_eq!(changed.iter().count(), if count < MOST_CHANGED { count + 1 } else { changed.parts.iter().flatten().count() });
        }
        assert_eq!(changed.iter().count(), 2 * PARTS);
        assert!(all.iter().all(|rect| changed.iter().any(|held| held.union(*rect) == held)));
        assert!(changed.iter().all(|held| held.right - held.left < 100.0 && held.bottom - held.top <= 104.0));
        // What is not seen changes nothing, and what is not known may be all of it.
        changed.add(rect(-9000, -9000, -8000, 9000));
        assert_eq!(changed.iter().count(), 2 * PARTS);
        changed.add(LtrbRect::INFINITE);
        assert!(changed.iter().any(|held| held == changed.target));
        changed.clear();
        assert_eq!(changed.iter().count(), 0);
    }

    /// Many rectangles become few that hold all of them, and those that are far from each other stay apart.
    #[test]
    fn many_rectangles_are_held_by_few() {
        let inside = rect(0, 0, 1000, 1000);
        let mut look = look(inside, (0.0, 0.0));
        let many = (0..400).map(|index| rect(index % 20 * 4, index / 20 * 4, index % 20 * 4 + 3, index / 20 * 4 + 3));
        let all: Vec<LtrbRect> = std::iter::once(rect(900, 900, 910, 910)).chain(many).collect();
        all.iter().for_each(|rect| look.add(*rect));
        assert_eq!(look.rects.len(), MOST_RECTS);
        assert!(all.iter().all(|rect| look.rects.iter().any(|held| held.union(*rect) == *held)));
        assert!(look.rects.iter().map(|rect| area(*rect)).sum::<f64>() < 3.0 * 80.0 * 80.0);
    }
}
