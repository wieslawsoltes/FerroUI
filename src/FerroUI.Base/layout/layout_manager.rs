use rustc_hash::FxHashMap;
use super::layout_queue::{ElementPlaces, LayoutQueue};
use super::window_layout_arena::{self, FLAG_ARRANGE_VALID, FLAG_MEASURE_VALID};
use super::{
    BringIntoViewRequest, EffectiveViewportChangedEventArgs, IBringIntoViewLayoutManager, ILayoutManager, ILayoutRoot,
    Layoutable,
};
use crate::animation::SignedDuration;
use crate::logging::{LogArea, LogEventLevel, Logger};
use crate::media::MediaContext;
use crate::rendering::LayoutPassTiming;
use crate::threading::Dispatcher;
use crate::utilities::HandlerList;
use crate::{Matrix, Rect, Ref, Size, Visual};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::ptr::NonNull;
use std::rc::{Rc, Weak};
use std::time::Duration;

pub(super) const MAX_PASSES: i32 = 10;

struct EffectiveViewportChangedListener {
    listener: Ref<Layoutable>,
    viewport: Cell<Option<Rect>>,
    arena_id: u16,
    layout_node: Cell<window_layout_arena::LayoutNodeId>,
}

impl Drop for EffectiveViewportChangedListener {
    fn drop(&mut self) {
        let node_id = self.layout_node.replace(window_layout_arena::LayoutNodeId::NONE);
        if node_id.is_some() {
            window_layout_arena::unregister_viewport_listener(self.arena_id, node_id);
            window_layout_arena::free_node(node_id);
        }
    }
}

/// Manages measuring and arranging of controls.
pub struct LayoutManager {
    this: Weak<LayoutManager>,
    owner: Weak<dyn ILayoutRoot>,
    /// Dedicated per-window SoA `WindowLayoutArena` identifier (`0` after disposal).
    arena_id: Cell<u16>,
    /// Inline fast-path flag mirroring `!effective_viewport_changed_listeners.is_empty()` to avoid
    /// TLS or `RefCell` lookups on every layout pass.
    has_viewport_listeners: Cell<bool>,
    /// Last `visual::geometry_version()` at which every viewport listener was evaluated cleanly.
    last_viewport_geometry_version: Cell<Option<u64>>,
    to_measure: RefCell<LayoutQueue<Ref<Layoutable>, ElementPlaces<0>>>,
    to_arrange: RefCell<LayoutQueue<Ref<Layoutable>, ElementPlaces<1>>>,
    to_arrange_after_measure: RefCell<Vec<Ref<Layoutable>>>,
    /// The places in `to_measure` among which are all elements the renderer has not heard of, from the first to beyond the last (see
    /// [`queue_left`](Self::queue_left)).
    left: Cell<(usize, usize)>,
    effective_viewport_changed_listeners: RefCell<Vec<Rc<EffectiveViewportChangedListener>>>,
    /// Not upstream: the copy of the listeners and the viewports of their ancestors that
    /// [`raise_effective_viewport_changed`](Self::raise_effective_viewport_changed) works on, kept
    /// for the next layout pass (empty between passes).
    effective_viewport_scratch: RefCell<(Vec<Rc<EffectiveViewportChangedListener>>, FxHashMap<usize, Rect>)>,
    bring_into_view_requests: RefCell<Option<Vec<Rc<dyn BringIntoViewRequest>>>>,
    disposed: Cell<bool>,
    queued: Cell<bool>,
    running: Cell<bool>,
    processing_bring_into_view_requests: Cell<bool>,
    total_pass_count: Cell<i32>,
    last_pass_timing: Cell<Option<LayoutPassTiming>>,
    layout_updated: HandlerList<dyn Fn()>,
    layout_pass_timed: RefCell<Option<Rc<dyn Fn(LayoutPassTiming)>>>,
    /// Whether the manager is registered to have its queues released once a burst is over (#836).
    resting: Cell<bool>,
    /// The way to the root of the elements of a queue, as far as it is known that nothing is to be done on it: elements above one another, the root
    /// first, all of them visible, in the tree of this manager and valid as `way_flags` says. Each has `FLAG_ON_WAY`: there the way of the next
    /// element ends, and with it an element that is to be laid out again is taken off, and those below it. It goes down as far as the way of another
    /// element can come to it. Empty between passes.
    way: RefCell<Vec<Ref<Layoutable>>>,
    /// `FLAG_MEASURE_VALID`, and `FLAG_ARRANGE_VALID` for an arrangement: what the elements of the way have. Zero before the first of a pass.
    way_flags: Cell<u8>,
    /// Whether an element was shown or hidden or left the tree since the way of the last element of a queue began.
    ways_changed: Cell<bool>,
    /// An element of a queue and those above it up to the way: while the way is looked for, when nothing runs that could free one of them. Kept for its
    /// memory.
    way_up: RefCell<Vec<NonNull<Layoutable>>>,
    /// Those above an element of a queue that are laid out with it or left on the way, the lowest first; empty then, and kept for its memory.
    above: RefCell<Vec<Ref<Layoutable>>>,
}

impl LayoutManager {
    /// Creates a layout manager for a layout root.
    pub fn new(owner: Weak<dyn ILayoutRoot>) -> Rc<Self> {
        let arena_id = window_layout_arena::alloc_window_arena();
        Rc::new_cyclic(|this| Self {
            this: this.clone(),
            owner,
            arena_id: Cell::new(arena_id),
            has_viewport_listeners: Cell::new(false),
            last_viewport_geometry_version: Cell::new(None),
            to_measure: RefCell::new(LayoutQueue::new(|v| !v.is_measure_valid())),
            to_arrange: RefCell::new(LayoutQueue::new(|v| !v.is_arrange_valid())),
            to_arrange_after_measure: RefCell::new(Vec::new()),
            left: Cell::new((0, 0)),
            effective_viewport_changed_listeners: RefCell::new(Vec::new()),
            effective_viewport_scratch: RefCell::new((Vec::new(), FxHashMap::default())),
            bring_into_view_requests: RefCell::new(None),
            disposed: Cell::new(false),
            queued: Cell::new(false),
            running: Cell::new(false),
            processing_bring_into_view_requests: Cell::new(false),
            total_pass_count: Cell::new(0),
            last_pass_timing: Cell::new(None),
            layout_updated: HandlerList::new(),
            layout_pass_timed: RefCell::new(None),
            resting: Cell::new(false),
            way: RefCell::default(),
            way_flags: Cell::new(0),
            ways_changed: Cell::new(false),
            way_up: RefCell::default(),
            above: RefCell::default(),
        })
    }

    /// An element was shown or hidden, or left the tree: it may be on the way, or have been above one that is. One that comes into the tree is on no
    /// way.
    pub(crate) fn ways_changed(&self) {
        self.ways_changed.set(true);
        self.cut_way(0);
    }

    /// Takes the elements of the way off beyond the first `count`.
    fn cut_way(&self, count: usize) {
        loop {
            let mut way = self.way.borrow_mut();
            if way.len() <= count {
                return;
            }
            let last = way.pop();
            // The last handle to an element may be this one.
            drop(way);
            if let Some(last) = last {
                last.set_is_on_way(false);
            }
        }
    }

    /// The place of an element on the way, where it is on it.
    #[inline]
    fn place_on_way(&self, control: &Layoutable) -> Option<usize> {
        if !control.is_on_way() {
            return None;
        }
        // Of the way of another manager, where an element of the queue came into its window.
        self.way.borrow().iter().rposition(|element| std::ptr::eq(&**element, control))
    }

    /// The elements of the queues are laid out: the next pass knows of no way.
    fn end_way(&self) {
        self.cut_way(0);
        self.way_flags.set(0);
    }

    /// An element is to be laid out: it is off the way, and those below it.
    #[inline]
    fn leave_way(&self, control: &Layoutable) {
        if let Some(place) = self.place_on_way(control) {
            self.cut_way(place);
        }
    }

    /// An element of the tree of this manager is to be measured.
    pub(crate) fn queue_measure(&self, control: &Layoutable) {
        if self.disposed.get() {
            return;
        }
        self.leave_way(control);
        if self.running.get() {
            crate::perf_count!(LayoutMeasureInvalidatedInPass);
        }
        self.to_measure.borrow_mut().enqueue(control.to_ref());
        self.queue_layout_pass();
    }

    /// The renderer hears of those that asked to be measured while their logical parent left, and are in the tree still.
    fn draw_those_that_stayed(&self) {
        let (first, end) = self.left.take();
        if end == 0 {
            return;
        }
        let queue = self.to_measure.borrow().items(first, end);
        for element in queue {
            if let Some(source) = element.presentation_source() {
                source.renderer().add_dirty_for_layout(&element);
            }
        }
    }

    /// [`queue_measure`](Self::queue_measure) for an element that leaves its logical parent together with one that was asked for just before, in the tree of
    /// this manager, whose renderer waits for the layout. Returns whether that is done: if not, the element asks as any other one.
    pub(crate) fn queue_left(&self, control: &Layoutable) -> bool {
        // While a pass runs it takes elements out of the queue: this one has no place that could be looked up later.
        if self.disposed.get() || self.running.get() {
            return false;
        }
        let place = self.to_measure.borrow().count();
        self.queue_measure(control);
        let end = self.to_measure.borrow().count();
        // One that is in the queue since before has another place there, or none that is known.
        if end == place {
            return false;
        }
        let (first, known) = self.left.get();
        self.left.set((if known == 0 { place } else { first }, end));
        true
    }

    /// An element of the tree of this manager is to be arranged.
    pub(crate) fn queue_arrange(&self, control: &Layoutable) {
        if self.disposed.get() {
            return;
        }
        self.leave_way(control);
        self.to_arrange.borrow_mut().enqueue(control.to_ref());
        self.queue_layout_pass();
    }

    /// After a pass over a large tree: the queues are released once the burst is over (#836,
    /// `utilities::resting`); the manager is registered with the job of its thread the first time.
    fn rest_after_burst(&self) {
        crate::utilities::rest_after_burst(&self.resting, || {
            let weak = self.this.clone();
            move || {
                let Some(manager) = weak.upgrade() else { return false };
                if let Ok(mut queue) = manager.to_measure.try_borrow_mut() {
                    queue.release_at_rest();
                }
                if let Ok(mut queue) = manager.to_arrange.try_borrow_mut() {
                    queue.release_at_rest();
                }
                true
            }
        });
    }

    /// Whether a layout pass is currently executing.
    pub fn is_in_layout_pass(&self) -> bool {
        self.running.get()
    }

    /// The number of layout passes executed so far.
    pub fn total_pass_count(&self) -> i32 {
        self.total_pass_count.get()
    }

    /// The latest completed pass's timing, when timing was requested by a log or callback.
    pub fn last_pass_timing(&self) -> Option<LayoutPassTiming> {
        self.last_pass_timing.get().filter(|timing| timing.pass_counter == self.total_pass_count())
    }

    /// The callback that receives the timing of each layout pass (C#
    /// `LayoutPassTimed`, internal), or `None`.
    pub fn layout_pass_timed(&self) -> Option<Rc<dyn Fn(LayoutPassTiming)>> {
        self.layout_pass_timed.borrow().clone()
    }

    /// Sets the callback that receives the timing of each layout pass.
    pub fn set_layout_pass_timed(&self, value: Option<Rc<dyn Fn(LayoutPassTiming)>>) {
        *self.layout_pass_timed.borrow_mut() = value;
    }

    /// The number of controls queued for measure. For tests.
    #[cfg(any(test, feature = "testing"))]
    pub fn to_measure_count(&self) -> usize {
        self.to_measure.borrow().count()
    }

    /// The number of controls queued for arrange. For tests.
    #[cfg(any(test, feature = "testing"))]
    pub fn to_arrange_count(&self) -> usize {
        self.to_arrange.borrow().count()
    }

    fn is_owned_root(&self, control: &Layoutable) -> bool {
        match (control.get_layout_root(), self.owner.upgrade()) {
            (Some(root), Some(owner)) => std::ptr::addr_eq(Rc::as_ptr(&root), Rc::as_ptr(&owner)),
            _ => false,
        }
    }

    fn is_root_visual(control: &Layoutable) -> bool {
        control.get_layout_root().is_some_and(|root| {
            let root_visual = root.root_visual();
            std::ptr::eq(&*root_visual as *const Layoutable, control as *const Layoutable)
        })
    }

    /// C# `Stopwatch.GetTimestamp()`: the clock of the dispatcher of the
    /// thread, in milliseconds.
    fn get_timestamp() -> i64 {
        Dispatcher::current_dispatcher().now()
    }

    fn execute_queued_layout_pass(&self) {
        if !self.queued.get() {
            return;
        }
        self.execute_layout_pass();
    }

    /// Attempts to execute each pending bring-into-view request once.
    ///
    /// Returns true if at least one request was executed; false if there was
    /// nothing to do or no request could make progress.
    fn process_bring_into_view_requests(&self) -> bool {
        if self.processing_bring_into_view_requests.get()
            || !self.bring_into_view_requests.borrow().as_ref().is_some_and(|requests| !requests.is_empty())
        {
            return false;
        }

        self.processing_bring_into_view_requests.set(true);
        let _guard = RunningGuard::flag(&self.processing_bring_into_view_requests);

        let is_at = |requests: &Option<Vec<Rc<dyn BringIntoViewRequest>>>, i: usize, request: &Rc<dyn BringIntoViewRequest>| {
            requests
                .as_ref()
                .and_then(|requests| requests.get(i))
                .is_some_and(|current| std::ptr::addr_eq(Rc::as_ptr(current), Rc::as_ptr(request)))
        };

        let mut executed_any = false;
        let mut i = 0;

        loop {
            let request = match self.bring_into_view_requests.borrow().as_ref().and_then(|requests| requests.get(i)) {
                Some(request) => request.clone(),
                None => break,
            };

            // The target has been detached, abort.
            if !self.is_owned_root(&request.target()) {
                let mut requests = self.bring_into_view_requests.borrow_mut();
                if is_at(&requests, i, &request) {
                    if let Some(requests) = requests.as_mut() {
                        requests.remove(i);
                    }
                }
                continue;
            }

            let executed = request.try_execute();
            executed_any |= executed;

            // Executing the request may have replaced it with a new one for
            // the same target.
            let mut requests = self.bring_into_view_requests.borrow_mut();
            if executed && is_at(&requests, i, &request) {
                if let Some(requests) = requests.as_mut() {
                    requests.remove(i);
                }
            } else {
                i += 1;
            }
        }

        executed_any
    }

    fn inner_layout_pass(&self) {
        for _ in 0..MAX_PASSES {
            crate::perf_count!(LayoutPassRounds);
            self.execute_measure_pass();
            self.execute_arrange_pass();
            // What the handlers of the pass wrote.
            #[cfg(feature = "language-binding")]
            crate::language_binding::look();

            // Those may be about an arrangement alone, and nobody asks for another pass while this one runs.
            if self.to_measure.borrow().count() == 0
                && (cfg!(not(feature = "language-binding")) || self.to_arrange.borrow().count() == 0)
            {
                break;
            }
        }
    }

    fn execute_measure_pass(&self) {
        while self.to_measure.borrow().count() > 0 {
            let control = self.to_measure.borrow_mut().dequeue();

            if !control.is_measure_valid() {
                let is_last = self.to_measure.borrow().count() == 0;
                self.lay_out(&control, FLAG_MEASURE_VALID, is_last);
            }
            self.to_arrange.borrow_mut().enqueue(control);
        }
    }

    fn execute_arrange_pass(&self) {
        while self.to_arrange.borrow().count() > 0 {
            let control = self.to_arrange.borrow_mut().dequeue();

            if !control.is_arrange_valid() {
                let is_last = self.to_arrange.borrow().count() == 0;
                if self.lay_out(&control, FLAG_MEASURE_VALID | FLAG_ARRANGE_VALID, is_last) {
                    self.to_arrange_after_measure.borrow_mut().push(control);
                }
            }
        }

        let pending = std::mem::take(&mut *self.to_arrange_after_measure.borrow_mut());
        for control in pending {
            // A control can move to another top level during the pass, and that one arranges it.
            if self.is_owned_root(&control) {
                self.invalidate_arrange(&control);
            }
        }
    }

    /// Measures an element and those above it that are invalid, those first, or arranges them, where `flags` have `FLAG_ARRANGE_VALID`: nothing, where
    /// one of them is hidden or not in the tree. Returns whether it, or one above it, is to be measured before it can be arranged.
    ///
    /// Not upstream, where each element goes to the root. Here the way ends at the first element that was on the way of the one before, as long as
    /// that one is as it was: all above it is, too. So the elements beside each other go to the root once, and so do an element and those above it
    /// that are laid out again because its size is another one. `is_last`: no other element of the queue comes after this one.
    fn lay_out(&self, control: &Ref<Layoutable>, flags: u8, is_last: bool) -> bool {
        if self.way_flags.replace(flags) != flags {
            self.cut_way(0);
        }

        // We don't try to store ordered invalidation lists, instead we traverse the tree upwards, and lay the controls closest to the root out
        // first. This has been shown by benchmarks to be the fastest and most memory-efficient algorithm.
        let mut way_up = std::mem::take(&mut *self.way_up.borrow_mut());
        let mut known = 0;
        // The highest element that is not laid out, and the lowest above the first one with more than one child, which nobody asks for at the last one.
        let (mut highest, mut shared) = (0, None);
        let mut next = NonNull::from(&**control);
        let is_shown = loop {
            // SAFETY: the queue holds the first, and the tree those above it: nothing runs before the handles are taken below.
            let at = unsafe { next.as_ref() };
            if !at.is_visible() || !at.is_attached_to_visual_tree() {
                break false;
            }
            let place = way_up.len();
            if !at.has_flags(flags) {
                highest = place;
            }
            if !is_last && place > 0 && shared.is_none() && at.visual_children_count() > 1 {
                shared = Some(place);
            }
            #[cfg(test)]
            WAY_STEPS.set(WAY_STEPS.get() + 1);
            way_up.push(next);
            // SAFETY: as above.
            let Some(element) = unsafe { at.visual_parent_unheld() }.and_then(|parent| parent.downcast_ref::<Layoutable>()) else { break true };
            #[cfg(test)]
            let place = shares_ways(|| self.place_on_way(element));
            #[cfg(not(test))]
            let place = self.place_on_way(element);
            if let Some(place) = place {
                known = place + 1;
                break true;
            }
            next = NonNull::from(element);
        };

        let mut measure_first = false;
        if is_shown {
            self.ways_changed.set(false);
            // The way of a later element comes to this one at an element with more than one child, so what is below the lowest of these is not left
            // behind. The last element leaves no way, unless its new size makes the one above it invalid: then that one comes next, and those above
            // it one after the other.
            let end = if is_last { 1 } else { shared.unwrap_or(way_up.len()) };
            // SAFETY: as above, for all that is read of `way_up` here.
            let leaves_way = end < way_up.len() && self.has_in_tree(unsafe { way_up[1].as_ref() });
            // Nothing has run since the way up, so those above the highest are as they were.
            let mut above = std::mem::take(&mut *self.above.borrow_mut());
            let held = if leaves_way { way_up.len() - 1 } else { highest };
            above.extend(way_up[1..=held].iter().map(|element| unsafe { element.as_ref() }.to_ref()));
            for place in (0..=highest).rev() {
                let element = if place == 0 { control } else { &above[place - 1] };
                if flags & FLAG_ARRANGE_VALID == 0 {
                    // If the control being measured has a valid measure here then its measure was handled by an ancestor and can be ignored. The
                    // measure may have also caused the control to be removed.
                    if !element.is_measure_valid() {
                        if Self::is_root_visual(element) {
                            element.measure(Size::INFINITY);
                        } else if let Some(previous) = element.previous_measure() {
                            element.measure(previous);
                        }
                    }
                } else if !element.is_measure_valid() {
                    measure_first = true;
                    break;
                } else if !element.is_arrange_valid() {
                    if Self::is_root_visual(element) {
                        element.arrange(Rect::from_size(element.desired_size()));
                    } else if let Some(previous) = element.previous_arrange() {
                        element.arrange(previous);
                    }
                }
            }
            if leaves_way && !(is_last && above[0].is_laid_out(flags)) {
                self.cut_way(known);
                // Not where an element of it was taken off since.
                if self.way.borrow().len() == known && !self.ways_changed.get() {
                    while above.len() >= end {
                        let Some(element) = above.pop().filter(|element| element.is_laid_out(flags)) else { break };
                        #[cfg(test)]
                        WAY_MARKS.set(WAY_MARKS.get() + 1);
                        element.set_is_on_way(true);
                        self.way.borrow_mut().push(element);
                    }
                }
            }
            above.clear();
            *self.above.borrow_mut() = above;
        }
        way_up.clear();
        *self.way_up.borrow_mut() = way_up;
        measure_first
    }

    /// Whether this manager lays out the tree an element is in, up to its root. One of the queue can have come into another window, whose manager hears
    /// what changes there, and the tree of a manager of its own is within one of a window (`own_layout`).
    fn has_in_tree(&self, control: &Layoutable) -> bool {
        let source = control.presentation_source();
        source.as_ref().and_then(|source| source.layout_and_renderer()).is_some_and(|(manager, _)| std::ptr::eq(manager, self))
    }

    fn queue_layout_pass(&self) {
        if !self.queued.get() && !self.running.get() {
            self.queued.set(true);
            let this = self.this.clone();
            MediaContext::instance().begin_invoke_on_render(Rc::new(move || {
                if let Some(this) = this.upgrade() {
                    this.execute_queued_layout_pass();
                }
            }));
        }
    }

    fn raise_effective_viewport_changed(&self) -> bool {
        if !self.has_effective_viewport_listeners() {
            return false;
        }
        let initial_version = crate::visual::geometry_version();
        if self.last_viewport_geometry_version.get() == Some(initial_version) {
            return false;
        }
        let start_count = self.to_measure.borrow().count() + self.to_arrange.borrow().count();

        // The viewports of the ancestors the listeners share are computed once in the pass while
        // nothing they are computed from changes (a handler of the event may change it, so the
        // version of the geometry is checked before each listener).
        let (mut listeners, mut ancestors) = std::mem::take(&mut *self.effective_viewport_scratch.borrow_mut());
        let mut version = initial_version;

        listeners.extend(self.effective_viewport_changed_listeners.borrow().iter().cloned());
        for l in &listeners {
            if !l.listener.is_attached_to_visual_tree() {
                continue;
            }
            let current = crate::visual::geometry_version();
            if current != version {
                ancestors.clear();
                version = current;
            }
            let viewport = Self::calculate_effective_viewport_with(&l.listener, &mut ancestors);
            if Some(viewport) != l.viewport.get() {
                l.listener.raise_effective_viewport_changed(&EffectiveViewportChangedEventArgs::new(viewport));
                l.viewport.set(Some(viewport));
            }
        }
        listeners.clear();
        ancestors.clear();
        *self.effective_viewport_scratch.borrow_mut() = (listeners, ancestors);
        #[cfg(feature = "language-binding")]
        crate::language_binding::look();

        let dirty = start_count != self.to_measure.borrow().count() + self.to_arrange.borrow().count();
        if !dirty && crate::visual::geometry_version() == initial_version {
            self.last_viewport_geometry_version.set(Some(initial_version));
        } else {
            self.last_viewport_geometry_version.set(None);
        }
        dirty
    }

    /// `CalculateEffectiveViewport` with the viewports of the ancestors in `ancestors` (by
    /// address; valid while the geometry of the visuals does not change): the steps of
    /// `CalculateEffectiveViewportCore` from the root down to the control, with the prefix of the
    /// walk of an ancestor shared by the listeners below it (DEVIATIONS.md, Layout).
    fn calculate_effective_viewport_with(control: &Visual, ancestors: &mut FxHashMap<usize, Rect>) -> Rect {
        let viewport = match control.visual_parent() {
            Some(parent) => Self::ancestor_viewport(&parent, ancestors),
            None => Rect::from_size(control.bounds().size()),
        };
        // The target: translated into its coordinate space, without its clip and transform.
        viewport.translate((-control.bounds().position()).into())
    }

    /// The viewport in the coordinate space of `control` as an ancestor of the target: its clip,
    /// its position and its render transform applied.
    fn ancestor_viewport(control: &Visual, ancestors: &mut FxHashMap<usize, Rect>) -> Rect {
        let key = control as *const Visual as usize;
        if let Some(viewport) = ancestors.get(&key) {
            return *viewport;
        }
        let mut viewport = match control.visual_parent() {
            Some(parent) => Self::ancestor_viewport(&parent, ancestors),
            None => Rect::from_size(control.bounds().size()),
        };
        viewport = viewport.translate((-control.bounds().position()).into());
        if control.has_render_transform() {
            if let Some(transform) = control.render_transform() {
                match transform.value().try_invert() {
                    Some(inverted_matrix) => {
                        let origin = control.render_transform_origin().to_pixels(control.bounds().size());
                        let offset = Matrix::create_translation(origin.x, origin.y);
                        viewport = viewport.transform_to_aabb(-offset * inverted_matrix * offset);
                    }
                    None => viewport = Rect::default(),
                }
            }
        }
        // ClipToBounds is expressed in the control's local coordinates and
        // moves with its render transform. Invert that transform before
        // intersecting: a rotated layout root can have untransformed bounds
        // entirely outside the parent's viewport while its rendered content
        // fills the viewport.
        if control.clip_to_bounds() {
            viewport = Rect::from_size(control.bounds().size()).intersect(viewport);
        }
        ancestors.insert(key, viewport);
        viewport
    }
}

impl ILayoutManager for LayoutManager {
    fn add_layout_updated(&self, handler: Rc<dyn Fn()>) -> u64 {
        self.layout_updated.add(handler)
    }

    fn remove_layout_updated(&self, token: u64) {
        self.layout_updated.remove(token);
    }

    fn invalidate_measure(&self, control: &Layoutable) {
        Dispatcher::verify_ui_access();

        if self.disposed.get() {
            return;
        }
        if !control.is_attached_to_visual_tree() {
            debug_assert!(
                false,
                "LayoutManager.InvalidateMeasure called on a control that is detached from the visual tree."
            );
            return;
        }
        if !self.is_owned_root(control) {
            crate::refuse!(Argument, return, "Attempt to call InvalidateMeasure on wrong LayoutManager.");
        }

        self.queue_measure(control);
    }

    fn invalidate_arrange(&self, control: &Layoutable) {
        Dispatcher::verify_ui_access();

        if self.disposed.get() {
            return;
        }
        if !control.is_attached_to_visual_tree() {
            debug_assert!(
                false,
                "LayoutManager.InvalidateArrange called on a control that is detached from the visual tree."
            );
            return;
        }
        if !self.is_owned_root(control) {
            crate::refuse!(Argument, return, "Attempt to call InvalidateArrange on wrong LayoutManager.");
        }

        self.queue_arrange(control);
    }

    fn execute_layout_pass(&self) {
        Dispatcher::ui_thread().verify_access();
        #[cfg(feature = "language-binding")]
        crate::language_binding::look();

        if self.disposed.get() {
            return;
        }

        if !self.running.get() {
            self.draw_those_that_stayed();
            crate::start_time!(Layout);
            const TIMING_LOG_LEVEL: LogEventLevel = LogEventLevel::Information;
            let capture_timing =
                self.layout_pass_timed.borrow().is_some() || Logger::is_enabled(TIMING_LOG_LEVEL, LogArea::LAYOUT);
            let mut starting_timestamp = 0;

            if capture_timing {
                if let Some(logger) = Logger::try_get(TIMING_LOG_LEVEL, LogArea::LAYOUT) {
                    logger.log_with_values(
                        Some(self as &dyn Any),
                        "Started layout pass. To measure: {Measure} To arrange: {Arrange}",
                        &[&self.to_measure.borrow().count(), &self.to_arrange.borrow().count()],
                    );
                }

                starting_timestamp = Self::get_timestamp();
            }

            self.to_measure.borrow_mut().begin_loop(MAX_PASSES);
            self.to_arrange.borrow_mut().begin_loop(MAX_PASSES);

            self.running.set(true);
            {
                let _guard = RunningGuard::new(&self.running);
                self.total_pass_count.set(self.total_pass_count.get() + 1);

                for _ in 0..MAX_PASSES {
                    self.inner_layout_pass();
                    if self.raise_effective_viewport_changed() {
                        continue;
                    }

                    // The layout is now stable: bring-into-view requests can
                    // execute against final bounds. Executing them typically
                    // changes scroll offsets, which invalidates layout again.
                    let has_processed = self.process_bring_into_view_requests();
                    #[cfg(feature = "language-binding")]
                    crate::language_binding::look();
                    if !has_processed
                        || (self.to_measure.borrow().count() == 0 && self.to_arrange.borrow().count() == 0)
                    {
                        break;
                    }
                }
            }

            self.end_way();
            let measure_burst = self.to_measure.borrow_mut().end_loop();
            if self.to_arrange.borrow_mut().end_loop() | measure_burst {
                self.rest_after_burst();
            }

            if capture_timing {
                let elapsed =
                    Duration::from_millis(Self::get_timestamp().saturating_sub(starting_timestamp).max(0) as u64);
                let timing = LayoutPassTiming::new(self.total_pass_count(), elapsed);
                self.last_pass_timing.set(Some(timing));
                let layout_pass_timed = self.layout_pass_timed.borrow().clone();
                if let Some(layout_pass_timed) = layout_pass_timed {
                    layout_pass_timed(timing);
                }

                if let Some(logger) = Logger::try_get(TIMING_LOG_LEVEL, LogArea::LAYOUT) {
                    logger.log_with_values(
                        Some(self as &dyn Any),
                        "Layout pass finished in {Time}",
                        &[&SignedDuration::from(elapsed)],
                    );
                }
            }
        } else if self.processing_bring_into_view_requests.get() {
            // A layout pass forced while executing a bring-into-view request
            // is part of the enclosing pass: run inner passes inline, and let
            // the enclosing pass raise the layout updated event once all
            // requests have been processed.
            for _ in 0..MAX_PASSES {
                self.inner_layout_pass();

                if !self.raise_effective_viewport_changed() {
                    break;
                }
            }

            return;
        } else {
            return;
        }

        self.queued.set(false);
        if !self.layout_updated.is_empty() {
            for (_, handler) in self.layout_updated.snapshot().iter() {
                handler();
            }
        }
    }

    fn execute_initial_layout_pass(&self) {
        if self.disposed.get() {
            return;
        }
        #[cfg(feature = "language-binding")]
        crate::language_binding::look();

        let Some(owner) = self.owner.upgrade() else { return };
        let root = owner.root_visual();

        crate::start_time!(Layout);
        self.running.set(true);
        {
            let _guard = RunningGuard::new(&self.running);
            self.lay_out(&root, FLAG_MEASURE_VALID, true);
            self.lay_out(&root, FLAG_MEASURE_VALID | FLAG_ARRANGE_VALID, true);
        }

        // Running the initial layout pass may have caused some control to be
        // invalidated so run a full layout pass now (this is usually due to
        // scrollbars: it's not known whether they will need to be shown until
        // the layout pass has run and if the first guess was incorrect the
        // layout will need to be updated).
        self.execute_layout_pass();
    }

    fn register_effective_viewport_listener(&self, control: &Layoutable) {
        let arena_id = self.arena_id.get();
        let node_id = window_layout_arena::ensure_node_in_arena(window_layout_arena::LayoutNodeId::NONE, arena_id);
        window_layout_arena::register_viewport_listener(arena_id, node_id);
        self.effective_viewport_changed_listeners.borrow_mut().push(Rc::new(EffectiveViewportChangedListener {
            listener: control.to_ref(),
            viewport: Cell::new(None),
            arena_id,
            layout_node: Cell::new(node_id),
        }));
        self.has_viewport_listeners.set(true);
        self.last_viewport_geometry_version.set(None);
    }

    fn unregister_effective_viewport_listener(&self, control: &Layoutable) {
        let mut listeners = self.effective_viewport_changed_listeners.borrow_mut();
        listeners.retain(|l| !std::ptr::eq(&*l.listener as *const Layoutable, control as *const Layoutable));
        self.has_viewport_listeners.set(!listeners.is_empty());
        self.last_viewport_geometry_version.set(None);
    }

    fn dispose(&self) {
        self.disposed.set(true);
        self.to_measure.borrow_mut().dispose();
        self.to_arrange.borrow_mut().dispose();
        *self.bring_into_view_requests.borrow_mut() = None;
        self.effective_viewport_changed_listeners.borrow_mut().clear();
        self.has_viewport_listeners.set(false);
        self.last_viewport_geometry_version.set(None);
        let arena_id = self.arena_id.replace(0);
        if arena_id != 0 {
            window_layout_arena::drop_window_arena(arena_id);
        }
    }

    fn as_bring_into_view_layout_manager(&self) -> Option<&dyn IBringIntoViewLayoutManager> {
        Some(self)
    }

    fn layout_arena_id(&self) -> u16 {
        self.arena_id.get()
    }

    #[inline(always)]
    fn has_effective_viewport_listeners(&self) -> bool {
        self.has_viewport_listeners.get()
    }
}

#[cfg(test)]
crate::ferro_thread_local! {
    /// How many elements of a queue took the way of the one before; `None` has each of them go to the root itself, for the tests that compare.
    pub(super) static SHARED_WAYS: Cell<Option<u32>> = const { Cell::new(Some(0)) };
    /// How many elements were looked at on the ways of those of the queues, each of these one of them.
    pub(super) static WAY_STEPS: Cell<u32> = const { Cell::new(0) };
    /// How many elements were left on the way for the next one of a queue.
    pub(super) static WAY_MARKS: Cell<u32> = const { Cell::new(0) };
}

/// The place `place` finds, unless each element is to go to the root itself.
#[cfg(test)]
fn shares_ways(place: impl FnOnce() -> Option<usize>) -> Option<usize> {
    let shared = SHARED_WAYS.get()?;
    let place = place();
    SHARED_WAYS.set(Some(shared + u32::from(place.is_some())));
    place
}

impl Drop for LayoutManager {
    fn drop(&mut self) {
        let arena_id = self.arena_id.replace(0);
        if arena_id != 0 {
            window_layout_arena::drop_window_arena(arena_id);
        }
    }
}

impl IBringIntoViewLayoutManager for LayoutManager {
    fn is_in_layout_pass(&self) -> bool {
        LayoutManager::is_in_layout_pass(self)
    }

    fn enqueue_bring_into_view(&self, request: Rc<dyn BringIntoViewRequest>) {
        Dispatcher::ui_thread().verify_access();

        if self.disposed.get() {
            return;
        }

        // The targets are read outside of the borrow of the queue.
        let target = request.target();
        let pending: Vec<_> = self.bring_into_view_requests.borrow().clone().unwrap_or_default();
        let existing = pending.iter().position(|existing| existing.target() == target);

        {
            let mut requests = self.bring_into_view_requests.borrow_mut();
            let requests = requests.get_or_insert_with(Vec::new);

            match existing.and_then(|i| requests.get_mut(i)) {
                Some(existing) => *existing = request,
                None => requests.push(request),
            }
        }

        // The request will usually be consumed by the already pending layout
        // pass that will lay out its target, but make sure a pass is scheduled
        // in case there is none.
        self.queue_layout_pass();
    }
}

crate::ferro_thread_local! {
    /// The layout passes in progress on this thread, of any layout manager.
    static LAYOUT_PASSES_RUNNING: Cell<u32> = const { Cell::new(0) };
}

/// Whether any layout manager of this thread is inside a layout pass.
pub(crate) fn any_layout_pass_running() -> bool {
    LAYOUT_PASSES_RUNNING.with(|running| running.get() > 0)
}

/// Clears a flag when dropped; a guard of a layout pass also counts the pass as running on the
/// thread while it lives ([`any_layout_pass_running`]).
struct RunningGuard<'a> {
    flag: &'a Cell<bool>,
    counts_pass: bool,
}

impl<'a> RunningGuard<'a> {
    /// The guard of a layout pass.
    fn new(running: &'a Cell<bool>) -> Self {
        LAYOUT_PASSES_RUNNING.with(|count| count.set(count.get() + 1));
        Self { flag: running, counts_pass: true }
    }

    /// A guard of a flag only, that is not a layout pass.
    fn flag(flag: &'a Cell<bool>) -> Self {
        Self { flag, counts_pass: false }
    }
}

impl Drop for RunningGuard<'_> {
    fn drop(&mut self) {
        if self.counts_pass {
            LAYOUT_PASSES_RUNNING.with(|count| count.set(count.get() - 1));
        }
        self.flag.set(false);
    }
}
