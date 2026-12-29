//! The input queue of a backend that handles input asynchronously (the
//! port of `Shared/RawEventGrouping.cs`, a source file the reference
//! compiles into every backend that uses it).
//!
//! While queueing, it groups Move and TouchUpdate events so that the
//! intermediate points of a move can be provided.

use ferroui_platform_core::threading::{Dispatcher, DispatcherPriority};
use ferroui_windowing_contracts::input::raw::{
    PlatformRawInputEvent, PlatformRawInputEventKind, PlatformRawPointerEvent, PlatformRawTouchEvent,
    RawPointerEventType, RawPointerPoint,
};
use ferroui_windowing_contracts::input::{IntermediatePoints, RawInputModifiers};
use std::cell::{Cell, LazyCell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::{Rc, Weak};
use std::sync::Arc;

/// A standalone raw input event.
pub type RawEvent = Rc<PlatformRawInputEvent>;
/// What handles a queued event.
pub type RawEventHandler = Rc<dyn Fn(RawEvent)>;

/// Where a grouper queues its events.
pub trait IRawEventGrouperDispatchQueue {
    fn add(&self, args: RawEvent, handler: RawEventHandler);
}

/// A queue that is emptied by whoever owns it (the event loop of the
/// platform).
#[derive(Default)]
pub struct ManualRawEventGrouperDispatchQueue {
    input_queue: RefCell<VecDeque<(RawEvent, RawEventHandler)>>,
}

impl ManualRawEventGrouperDispatchQueue {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn has_jobs(&self) -> bool {
        !self.input_queue.borrow().is_empty()
    }

    pub fn dispatch_next(&self) {
        let next = self.input_queue.borrow_mut().pop_front();
        let Some((args, handler)) = next else {
            return;
        };
        handler(args);
    }
}

impl IRawEventGrouperDispatchQueue for ManualRawEventGrouperDispatchQueue {
    fn add(&self, args: RawEvent, handler: RawEventHandler) {
        self.input_queue.borrow_mut().push_back((args, handler));
    }
}

/// A queue that empties itself through the dispatcher, at input priority.
pub struct AutomaticRawEventGrouperDispatchQueue {
    this: Weak<AutomaticRawEventGrouperDispatchQueue>,
    input_queue: RefCell<VecDeque<(RawEvent, RawEventHandler)>>,
    dispatcher: Arc<Dispatcher>,
}

impl AutomaticRawEventGrouperDispatchQueue {
    pub fn new(dispatcher: Option<Arc<Dispatcher>>) -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            this: this.clone(),
            input_queue: RefCell::new(VecDeque::new()),
            dispatcher: dispatcher.unwrap_or_else(Dispatcher::current_dispatcher),
        })
    }

    fn post_dispatch(&self) {
        let this = self.this.clone();
        self.dispatcher.post_local(
            move || {
                if let Some(this) = this.upgrade() {
                    this.dispatch_from_queue();
                }
            },
            DispatcherPriority::INPUT,
        );
    }

    fn dispatch_from_queue(&self) {
        loop {
            let next = self.input_queue.borrow_mut().pop_front();
            let Some((args, handler)) = next else {
                return;
            };

            handler(args);

            // The priority above input (`DispatcherPriority.Input + 1`) is the default one.
            if self.dispatcher.has_jobs_with_priority(DispatcherPriority::DEFAULT) {
                self.post_dispatch();
                return;
            }
        }
    }
}

impl IRawEventGrouperDispatchQueue for AutomaticRawEventGrouperDispatchQueue {
    fn add(&self, args: RawEvent, handler: RawEventHandler) {
        let count = {
            let mut queue = self.input_queue.borrow_mut();
            queue.push_back((args, handler));
            queue.len()
        };

        if count == 1 {
            self.post_dispatch();
        }
    }
}

struct MergedMoveState {
    intermediate: Vec<RawPointerPoint>,
    latest_point: RawPointerPoint,
    latest_timestamp: u64,
    latest_modifiers: RawInputModifiers,
}

struct GrouperState {
    event_callback: RawEventHandler,
    last_touch_points: RefCell<HashMap<i64, RawEvent>>,
    last_event: RefCell<Option<RawEvent>>,
    /// Coalesced move history and latest state keyed by the address of the
    /// originally queued [`PlatformRawInputEvent`].
    merged: RefCell<HashMap<usize, MergedMoveState>>,
    disposed: Cell<bool>,
}

/// Queues raw input events and merges consecutive pointer moves.
pub struct RawEventGrouper {
    state: Rc<GrouperState>,
    queue: Rc<dyn IRawEventGrouperDispatchQueue>,
    dispatch: RawEventHandler,
}

fn same_event(a: &RawEvent, b: &RawEvent) -> bool {
    std::ptr::addr_eq(Rc::as_ptr(a), Rc::as_ptr(b))
}

fn event_key(ev: &RawEvent) -> usize {
    Rc::as_ptr(ev) as usize
}

fn pointer_move_info(ev: &PlatformRawInputEvent) -> Option<(RawPointerEventType, RawPointerPoint, RawInputModifiers, Option<i64>)> {
    match ev.kind() {
        PlatformRawInputEventKind::Pointer(p) => Some((p.event_type, p.point, p.input_modifiers, None)),
        PlatformRawInputEventKind::Touch(t) => Some((t.event_type, t.point, t.input_modifiers, Some(t.raw_pointer_id))),
        _ => None,
    }
}

fn clone_point_fields(point: RawPointerPoint) -> RawPointerPoint {
    let mut merged = RawPointerPoint::new();
    merged.position = point.position;
    merged.pressure = point.pressure;
    merged.set_contact_rect(point.contact_rect());
    merged.twist = point.twist;
    merged.x_tilt = point.x_tilt;
    merged.y_tilt = point.y_tilt;
    merged
}

impl RawEventGrouper {
    pub fn new(
        event_callback: impl Fn(RawEvent) + 'static,
        queue: Option<Rc<dyn IRawEventGrouperDispatchQueue>>,
    ) -> Self {
        let state = Rc::new(GrouperState {
            event_callback: Rc::new(event_callback),
            last_touch_points: RefCell::new(HashMap::new()),
            last_event: RefCell::new(None),
            merged: RefCell::new(HashMap::new()),
            disposed: Cell::new(false),
        });
        let queue = queue.unwrap_or_else(|| AutomaticRawEventGrouperDispatchQueue::new(None));
        let dispatch: RawEventHandler = {
            let state = state.clone();
            Rc::new(move |ev| Self::dispatch(&state, ev))
        };
        Self { state, queue, dispatch }
    }

    fn add_to_queue(&self, args: RawEvent) {
        *self.state.last_event.borrow_mut() = Some(args.clone());
        self.queue.add(args, self.dispatch.clone());
    }

    fn materialize(ev: RawEvent, merged: Option<MergedMoveState>) -> RawEvent {
        let Some(merged) = merged else {
            return ev;
        };
        let intermediate = merged.intermediate;
        let points: IntermediatePoints = Rc::new(LazyCell::new(Box::new(move || Some(intermediate))));
        let new_kind = match ev.kind() {
            PlatformRawInputEventKind::Pointer(p) => PlatformRawInputEventKind::Pointer(PlatformRawPointerEvent {
                event_type: p.event_type,
                point: merged.latest_point,
                raw_pointer_id: p.raw_pointer_id,
                input_modifiers: merged.latest_modifiers,
                intermediate_points: Some(points),
                platform_event_cookie: p.platform_event_cookie,
                platform_cookie_data: p.platform_cookie_data.clone(),
            }),
            PlatformRawInputEventKind::Touch(t) => PlatformRawInputEventKind::Touch(PlatformRawTouchEvent {
                event_type: t.event_type,
                point: merged.latest_point,
                raw_pointer_id: t.raw_pointer_id,
                input_modifiers: merged.latest_modifiers,
                intermediate_points: Some(points),
                platform_event_cookie: t.platform_event_cookie,
                platform_cookie_data: t.platform_cookie_data.clone(),
            }),
            _ => return ev,
        };
        let rebuilt = PlatformRawInputEvent::new(
            ev.window_id(),
            ev.device_id(),
            ev.device_kind(),
            merged.latest_timestamp,
            new_kind,
        )
        .with_device_hint(ev.device_hint.clone());
        rebuilt.set_handled(ev.handled());
        Rc::new(rebuilt)
    }

    fn dispatch(state: &Rc<GrouperState>, ev: RawEvent) {
        let merged = state.merged.borrow_mut().remove(&event_key(&ev));
        if !state.disposed.get() {
            let is_last = state.last_event.borrow().as_ref().is_some_and(|last| same_event(last, &ev));
            if is_last {
                *state.last_event.borrow_mut() = None;
            }

            if let PlatformRawInputEventKind::Touch(touch) = ev.kind() {
                if touch.event_type == RawPointerEventType::TouchUpdate {
                    state.last_touch_points.borrow_mut().remove(&touch.raw_pointer_id);
                }
            }

            let out = Self::materialize(ev, merged);
            (state.event_callback)(out);
        }
    }

    pub fn handle_event(&self, args: RawEvent) {
        /*
         Try to update already enqueued events if
         1) they are still not handled (_lastEvent and _lastTouchPoints shouldn't contain said event in that case)
         2) previous event belongs to the same "event block", events in the same block:
           - belong from the same device
           - are pointer move events (Move/TouchUpdate)
           - have the same type
           - have same modifiers

         Even if nothing is updated and the event is actually enqueued, we need to update the relevant tracking info
        */
        let last_event = self.state.last_event.borrow().clone();
        let merged = (|| {
            let (cur_type, cur_point, cur_mods, cur_touch_id) = pointer_move_info(&args)?;
            let last_event = last_event.as_ref()?;
            let (last_type, _, last_initial_mods, _) = pointer_move_info(last_event)?;
            let last_mods = self
                .state
                .merged
                .borrow()
                .get(&event_key(last_event))
                .map(|m| m.latest_modifiers)
                .unwrap_or(last_initial_mods);
            let same_block = last_event.device_id() == args.device_id()
                && last_event.device_kind() == args.device_kind()
                && last_mods == cur_mods
                && last_type == cur_type
                && matches!(last_type, RawPointerEventType::Move | RawPointerEventType::TouchUpdate);
            if !same_block {
                return None;
            }

            if let Some(touch_id) = cur_touch_id {
                let last_touch_event = self.state.last_touch_points.borrow().get(&touch_id).cloned();
                match last_touch_event {
                    Some(last_touch_event) => {
                        Self::merge_events(&self.state, &last_touch_event, cur_point, args.timestamp(), cur_mods);
                    }
                    None => {
                        self.state.last_touch_points.borrow_mut().insert(touch_id, args.clone());
                        self.add_to_queue(args.clone());
                    }
                }
            } else {
                Self::merge_events(&self.state, last_event, cur_point, args.timestamp(), cur_mods);
            }

            Some(())
        })();
        if merged.is_some() {
            return;
        }

        self.state.last_touch_points.borrow_mut().clear();
        if let PlatformRawInputEventKind::Touch(touch) = args.kind() {
            if touch.event_type == RawPointerEventType::TouchUpdate {
                self.state.last_touch_points.borrow_mut().insert(touch.raw_pointer_id, args.clone());
            }
        }
        self.add_to_queue(args);
    }

    fn merge_events(
        state: &GrouperState,
        last: &RawEvent,
        current_point: RawPointerPoint,
        current_timestamp: u64,
        current_modifiers: RawInputModifiers,
    ) {
        let Some((_, initial_point, _, _)) = pointer_move_info(last) else {
            return;
        };
        let mut map = state.merged.borrow_mut();
        let entry = map.entry(event_key(last)).or_insert_with(|| MergedMoveState {
            intermediate: Vec::new(),
            latest_point: initial_point,
            latest_timestamp: last.timestamp(),
            latest_modifiers: current_modifiers,
        });
        entry.intermediate.push(clone_point_fields(entry.latest_point));
        entry.latest_point.position = current_point.position;
        entry.latest_timestamp = current_timestamp;
        entry.latest_modifiers = current_modifiers;
    }

    pub fn dispose(&self) {
        self.state.disposed.set(true);
        *self.state.last_event.borrow_mut() = None;
        self.state.last_touch_points.borrow_mut().clear();
        self.state.merged.borrow_mut().clear();
    }
}
