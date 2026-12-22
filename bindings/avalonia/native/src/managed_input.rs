//! The input of the elements of .NET: the events FerroUI routes are told to the .NET objects on their
//! route, and the events .NET raises are routed by FerroUI. There is one route and one set of arguments;
//! .NET sees them through an [`InputEvent`], made once for an event and the same on all of its route.
//!
//! An object is called for an event in two ways (`managed_events`, generated): where its class overrides
//! the member of the event, in place of the member of the FerroUI class, which `base.` runs; and after the
//! class for its handlers, where it says it has some ([`ferro_avalonia_hears`]).

use crate::managed::{address_of, callbacks, change_interest, interest_of, leaf, not_supported, peer_data, status_of};
use crate::managed_calls::ManagedCallbacks;
use crate::managed_events::{self as events, InputEvent};
use crate::managed_media::give;
use crate::managed_services::data_of_drag;
use crate::managed_trees::visual_root;
use ferroui_base::input::gesture_recognizers::GestureRecognizer;
use ferroui_base::input::{
    ContextRequestedEventArgs, DragDropEffects, DragEventArgs, FindNextElementOptions, FocusChangedEventArgs, FocusChangingEventArgs, FocusManager, HoldingRoutedEventArgs, ICommand, IPointer,
    InputElement, Key, KeyDeviceType, KeyEventArgs, KeyModifiers, KeyboardDevice, MouseButton, NavigationMethod, PhysicalKey,
    PinchEndedEventArgs, PinchEventArgs, Pointer, PointerCaptureLostEventArgs, PointerDeltaEventArgs, PointerEventArgs, PointerPoint, PointerPressedEventArgs,
    PointerReleasedEventArgs, PointerType, PointerWheelEventArgs, PullDirection, PullGestureEndedEventArgs, PullGestureEventArgs,
    ScrollGestureEndedEventArgs, ScrollGestureEventArgs, ScrollGestureInertiaStartingEventArgs, SwipeGestureEndedEventArgs, SwipeGestureEventArgs, TappedEventArgs,
    TextInputEventArgs, VectorEventArgs, XYFocusNavigationStrategy,
};
use ferroui_base::interactivity::{CancelRoutedEventArgs, IRoutedEventArgs, Interactive, RoutedEvent, RoutedEventArgs, RoutingStrategies};
use ferroui_base::reactive::{Disposable, Subscription};
use ferroui_base::{BoxedValue, FerroObject, Point, Rect, Ref, Size, StyledElement, Upcast, Vector, Visual, WeakRef};
use ferroui_capi::{known_handle, object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_NULL_POINTER, FERRO_OK, FERRO_TYPE_MISMATCH};
use ferroui_capi_base::{opaque, FerroBasePointerPointProperties, FerroBaseRect, FerroSlice};
use ferroui_controls::{Button, DrawerClosingEventArgs, MenuItem, NativeMenuItem, RefreshCompletionDeferral, RefreshRequestedEventArgs, RequestBringIntoViewEventArgs, SizeChangedEventArgs, SpinDirection, SpinEventArgs, SplitButton, TextChangedEventArgs, TextChangingEventArgs, TransitionCompletedEventArgs, TrayIcon};
use std::cell::{Cell, RefCell, UnsafeCell};
use std::ffi::c_void;
use std::rc::{Rc, Weak};

/// An event being routed that .NET knows.
struct Active {
    /// The address of its arguments, which live through the route.
    address: usize,
    args: *const dyn IRoutedEventArgs,
    kind: i32,
    /// The same as in the event.
    sequence: i64,
    /// What both sides see of the event: one for all of the route, which .NET gets by its address.
    event: Rc<UnsafeCell<InputEvent>>,
}

impl Active {
    fn is(&self, address: usize, kind: i32) -> bool {
        self.address == address && self.kind == kind
    }
}

/// The first number of a plain event.
const PLAIN_EVENTS: i32 = 64;
/// The first number of an event without a bit of its own in the interest of an element: the events from here on, the plain ones too, have the last one.
const SHARED_INTEREST: i32 = 31;

// What .NET hears of an event (`how` of [`ferro_avalonia_listen`]); 1: the elements that ask for it.
const HEARS_ELEMENTS: u32 = 1;
const HEARS_CLASS: u32 = 2;
const HEARS_END: u32 = 4;
/// .NET has key bindings: it runs them before the event of the key (phase 4).
const HEARS_KEYS: u32 = 16;
/// The end of the route is told to [`route_finished`], which forgets the event.
const FOLLOWED: u32 = 8;

ferroui_base::ferro_thread_local! {
    /// The events being routed, the innermost last.
    static ACTIVE: RefCell<Vec<Active>> = const { RefCell::new(Vec::new()) };
    static SEQUENCE: Cell<i64> = const { Cell::new(0) };
    /// What both sides know of an event, by its number.
    static EVENTS: RefCell<Vec<Option<&'static FerroRoutedEvent>>> = const { RefCell::new(Vec::new()) };
    /// The plain events .NET knows, in the order of their numbers.
    static PLAIN: RefCell<Vec<RoutedEvent>> = const { RefCell::new(Vec::new()) };
    static POINTERS: RefCell<Vec<(i32, Weak<dyn IPointer>)>> = const { RefCell::new(Vec::new()) };
    /// The pointers .NET made.
    static OWN_POINTERS: RefCell<Vec<Rc<dyn IPointer>>> = const { RefCell::new(Vec::new()) };
}

// ---- the objects --------------------------------------------------------------------------------

/// The .NET object of an element, or of the nearest element around it that has one.
pub(crate) fn data_of(object: &FerroObject) -> *mut c_void {
    if let Some(data) = peer_data(object) {
        return data;
    }
    let mut current = parent_of(object);
    let mut below: Option<usize> = None;
    while let Some(element) = current {
        let root: &FerroObject = (*element).upcast();
        if let Some(data) = peer_data(root) {
            return data;
        }
        // The host of a window is its visual parent and its logical child.
        current = parent_of(root).filter(|parent| below != Some(address_of((**parent).upcast())));
        below = Some(address_of(root));
    }
    std::ptr::null_mut()
}

fn parent_of(object: &FerroObject) -> Option<Ref<StyledElement>> {
    if let Some(parent) = object.downcast_ref::<Visual>().and_then(Visual::visual_parent) {
        return Some(parent.upcast());
    }
    object.downcast_ref::<StyledElement>()?.parent()
}

fn data_of_element(element: Option<&Ref<InputElement>>) -> *mut c_void {
    element.map_or(std::ptr::null_mut(), |element| data_of((**element).upcast()))
}

// ---- the arguments ------------------------------------------------------------------------------

/// An event without anything in it.
pub(crate) fn empty_event() -> InputEvent {
    // SAFETY: the event is numbers and pointers, for which zero is a value.
    unsafe { std::mem::zeroed() }
}

fn remember_pointer(pointer: &Rc<dyn IPointer>) -> i32 {
    let id = pointer.id();
    POINTERS.with(|pointers| {
        let mut pointers = pointers.borrow_mut();
        if !pointers.iter().any(|(known, weak)| *known == id && weak.strong_count() != 0) {
            pointers.retain(|(known, weak)| *known != id && weak.strong_count() != 0);
            pointers.push((id, Rc::downgrade(pointer)));
        }
    });
    id
}

pub(crate) fn pointer_with(id: i32) -> Option<Rc<dyn IPointer>> {
    POINTERS.with(|pointers| pointers.borrow().iter().find(|(known, _)| *known == id).and_then(|(_, weak)| weak.upgrade()))
}

pub(crate) fn read_pointer(event: &mut InputEvent, pointer: &Rc<dyn IPointer>) {
    event.pointer = remember_pointer(pointer);
    event.pointer_type = pointer.type_() as i32;
    event.is_primary = i32::from(pointer.is_primary());
}

/// The root of .NET, where it is another one than that of the arguments: a window of FerroUI is in a host, whose place the arguments have.
fn root_of_net(args: &dyn IRoutedEventArgs) -> Option<Ref<Visual>> {
    let source = args.as_routed_event_args().source()?;
    let visual = source.downcast_ref::<Visual>()?;
    visual_root(visual).filter(|root| visual.visual_root().is_none_or(|host| !host.ptr_eq(root)))
}

/// Reads the arguments of a pointer; the position is one in `root`, that of the arguments without one.
fn read_pointer_args(event: &mut InputEvent, args: &PointerEventArgs, root: Option<&Ref<Visual>>) {
    read_pointer(event, args.pointer());
    let position = args.get_position(root.map(|root| &**root));
    event.has_position = 1;
    (event.x, event.y) = (position.x, position.y);
    event.timestamp = args.timestamp();
    event.modifiers = args.key_modifiers().bits();
    event.properties = FerroBasePointerPointProperties::from_rust(&args.properties());
}

fn read_text(event: &mut InputEvent, text: Option<&String>) {
    if let Some(text) = text {
        event.text = text.as_ptr();
        event.text_length = text.len() as i64;
    }
}

/// What the arguments of an event carry.
fn read(args: &dyn IRoutedEventArgs, kind: i32, sequence: i64) -> InputEvent {
    let mut event = InputEvent { kind, sequence, ..empty_event() };
    if let Some(source) = args.as_routed_event_args().source() {
        event.source = data_of(&source);
        let root = source.downcast_ref::<Visual>().and_then(visual_root);
        event.root = root.as_ref().and_then(|root| peer_data((**root).upcast())).unwrap_or(std::ptr::null_mut());
    }
    let root = root_of_net(args);
    let root = root.as_ref();
    if let Some(pointer) = args.downcast_ref::<PointerEventArgs>() {
        read_pointer_args(&mut event, pointer, root);
        if let Some(pressed) = args.downcast_ref::<PointerPressedEventArgs>() {
            event.count = pressed.click_count();
        } else if let Some(released) = args.downcast_ref::<PointerReleasedEventArgs>() {
            event.button = released.initial_press_mouse_button() as i32;
        } else if let Some(wheel) = args.downcast_ref::<PointerWheelEventArgs>() {
            (event.delta_x, event.delta_y) = (wheel.delta().x, wheel.delta().y);
        } else if let Some(moved) = args.downcast_ref::<PointerDeltaEventArgs>() {
            (event.delta_x, event.delta_y) = (moved.delta().x, moved.delta().y);
        }
    } else if let Some(key) = args.downcast_ref::<KeyEventArgs>() {
        event.key = key.key as i32;
        event.physical_key = key.physical_key as i32;
        event.device = key.key_device_type as i32;
        event.modifiers = key.key_modifiers.bits();
        read_text(&mut event, key.key_symbol.as_ref());
    } else if let Some(input) = args.downcast_ref::<TextInputEventArgs>() {
        read_text(&mut event, input.text.as_ref());
    } else if let Some(tapped) = args.downcast_ref::<TappedEventArgs>() {
        read_pointer(&mut event, tapped.pointer());
        let position = tapped.get_position(root.map(|root| &**root));
        (event.x, event.y) = (position.x, position.y);
        event.modifiers = tapped.key_modifiers().bits();
        event.timestamp = tapped.timestamp();
    } else if let Some(focus) = args.downcast_ref::<FocusChangedEventArgs>() {
        event.old_focus = data_of_element(focus.old_focused_element.as_ref());
        event.new_focus = data_of_element(focus.new_focused_element.as_ref());
        event.count = focus.navigation_method as i32;
        event.modifiers = focus.key_modifiers.bits();
    } else if let Some(focus) = args.downcast_ref::<FocusChangingEventArgs>() {
        event.old_focus = data_of_element(focus.old_focused_element.as_ref());
        event.new_focus = data_of_element(focus.new_focused_element().as_ref());
        event.count = focus.navigation_method as i32;
        event.modifiers = focus.key_modifiers.bits();
    } else if let Some(lost) = args.downcast_ref::<PointerCaptureLostEventArgs>() {
        read_pointer(&mut event, lost.pointer());
    } else if let Some(holding) = args.downcast_ref::<HoldingRoutedEventArgs>() {
        read_pointer_args(&mut event, holding.pointer_event_args(), root);
        event.count = holding.holding_state() as i32;
        (event.delta_x, event.delta_y) = (holding.position().x, holding.position().y);
    } else if let Some(vector) = args.downcast_ref::<VectorEventArgs>() {
        (event.x, event.y) = (vector.vector.x, vector.vector.y);
    } else if let Some(swipe) = args.downcast_ref::<SwipeGestureEventArgs>() {
        event.count = swipe.id();
        (event.delta_x, event.delta_y) = (swipe.delta().x, swipe.delta().y);
        (event.x, event.y) = (swipe.velocity().x, swipe.velocity().y);
    } else if let Some(swipe) = args.downcast_ref::<SwipeGestureEndedEventArgs>() {
        event.count = swipe.id();
        (event.x, event.y) = (swipe.velocity().x, swipe.velocity().y);
    } else if let Some(pinch) = args.downcast_ref::<PinchEventArgs>() {
        (event.x, event.y) = (pinch.scale_origin().x, pinch.scale_origin().y);
        event.contact = [pinch.scale(), pinch.angle(), pinch.angle_delta(), 0.0];
    } else if let Some(pull) = args.downcast_ref::<PullGestureEventArgs>() {
        (event.count, event.button) = (pull.id(), pull.pull_direction() as i32);
        (event.delta_x, event.delta_y) = (pull.delta().x, pull.delta().y);
    } else if let Some(pull) = args.downcast_ref::<PullGestureEndedEventArgs>() {
        (event.count, event.button) = (pull.id(), pull.pull_direction() as i32);
    } else if let Some(scroll) = args.downcast_ref::<ScrollGestureEventArgs>() {
        event.count = scroll.id();
        (event.delta_x, event.delta_y) = (scroll.delta().x, scroll.delta().y);
    } else if let Some(scroll) = args.downcast_ref::<ScrollGestureEndedEventArgs>() {
        event.count = scroll.id();
    } else if let Some(scroll) = args.downcast_ref::<ScrollGestureInertiaStartingEventArgs>() {
        event.count = scroll.id();
        (event.delta_x, event.delta_y) = (scroll.inertia().x, scroll.inertia().y);
    } else if let Some(request) = args.downcast_ref::<RequestBringIntoViewEventArgs>() {
        event.new_focus = request.target_object.as_ref().map_or(std::ptr::null_mut(), |target| data_of((**target).upcast()));
    } else if let Some(spin) = args.downcast_ref::<SpinEventArgs>() {
        event.count = i32::from(spin.direction() == SpinDirection::Decrease);
        event.button = i32::from(spin.using_mouse_wheel());
    } else if let Some(sized) = args.downcast_ref::<SizeChangedEventArgs>() {
        let (before, now) = (sized.previous_size(), sized.new_size());
        (event.x, event.y, event.delta_x, event.delta_y) = (before.width, before.height, now.width, now.height);
    } else if let Some(shown) = args.downcast_ref::<TransitionCompletedEventArgs>() {
        event.count = i32::from(shown.has_run_to_completion());
        event.contents = crate::managed_content::contents_of([shown.from(), shown.to()]);
    } else if let Some(request) = args.downcast_ref::<RefreshRequestedEventArgs>() {
        // The arguments .NET makes own the handle.
        event.transfer = opaque::insert_rc(request.deferral().clone()) as i64;
    } else if let Some(drag) = args.downcast_ref::<DragEventArgs>() {
        // The position is one in the target, which is the source.
        if let Some(target) = args.as_routed_event_args().source().and_then(|source| source.cast::<Visual>()) {
            let position = drag.get_position(&target);
            (event.x, event.y) = (position.x, position.y);
        }
        event.modifiers = drag.key_modifiers().bits();
        event.transfer = data_of_drag(drag);
    } else if let Some(position) = args.downcast_ref::<ContextRequestedEventArgs>().and_then(|e| e.try_get_position(root.and_then(|root| root.downcast_ref::<InputElement>()))) {
        event.has_position = 1;
        (event.x, event.y) = (position.x, position.y);
    }
    event
}

fn address_of_args(args: &dyn IRoutedEventArgs) -> usize {
    args as *const dyn IRoutedEventArgs as *const () as usize
}

/// The event `args` is, read when .NET is first told of it.
fn active(args: &dyn IRoutedEventArgs, kind: i32) -> Rc<UnsafeCell<InputEvent>> {
    let address = address_of_args(args);
    let known = ACTIVE.with(|all| all.borrow().iter().rev().find(|active| active.is(address, kind)).map(|active| active.event.clone()));
    known.unwrap_or_else(|| {
        activate(args, read(args, kind, next_sequence()))
    })
}

fn next_sequence() -> i64 {
    SEQUENCE.with(|next| {
        next.set(next.get() + 1);
        next.get()
    })
}

fn activate(args: &dyn IRoutedEventArgs, event: InputEvent) -> Rc<UnsafeCell<InputEvent>> {
    // SAFETY: only the lifetime is changed: an event leaves the list when its route ends (`route_finished`,
    // and `ferro_avalonia_input_raise` for one .NET raised), and its arguments outlive the route.
    let args = unsafe { std::mem::transmute::<*const dyn IRoutedEventArgs, *const (dyn IRoutedEventArgs + 'static)>(args) };
    let (kind, sequence, event) = (event.kind, event.sequence, Rc::new(UnsafeCell::new(event)));
    ACTIVE.with(|all| all.borrow_mut().push(Active { address: address_of_args_raw(args), args, kind, sequence, event: event.clone() }));
    event
}

/// Runs `body` with the press of a pointer that is being handled, where one is.
pub(crate) fn with_press<T>(body: impl FnOnce(&PointerPressedEventArgs) -> T) -> Option<T> {
    let args = ACTIVE.with(|all| all.borrow().iter().rev().map(|active| active.args).find(|args| {
        // SAFETY: the arguments of an event in the list live (`activate`).
        unsafe { &**args }.downcast_ref::<PointerPressedEventArgs>().is_some()
    }))?;
    // SAFETY: as above.
    unsafe { &*args }.downcast_ref::<PointerPressedEventArgs>().map(body)
}

fn address_of_args_raw(args: *const dyn IRoutedEventArgs) -> usize {
    args as *const () as usize
}

/// Gives the arguments of the event `sequence` to `body`, while it is handled.
pub(crate) fn active_args(sequence: i64, body: impl FnOnce(&dyn IRoutedEventArgs)) {
    let args = ACTIVE.with(|all| all.borrow().iter().rev().find(|active| active.sequence == sequence).map(|active| active.args));
    if let Some(args) = args {
        // SAFETY: the arguments of an event in the list live (`activate`).
        body(unsafe { &*args });
    }
}

/// The number of the event of arguments, by which .NET knows it.
fn number_of_args(args: &dyn IRoutedEventArgs) -> Option<i32> {
    let event = args.as_routed_event_args().routed_event()?;
    (0..PLAIN_EVENTS).map_while(|number| Some((number, event_of(number)?))).find(|(_, known)| *known == event).map(|(number, _)| number)
}

/// Asks .NET something about an event, which it knows by the time of its route. `None`: .NET does not know such events.
pub(crate) fn ask<T>(args: &dyn IRoutedEventArgs, body: impl FnOnce(*mut InputEvent) -> T) -> Option<T> {
    let kind = number_of_args(args)?;
    let address = address_of_args(args);
    let count = ACTIVE.with(|all| all.borrow().len());
    let is_routed = ACTIVE.with(|all| all.borrow().iter().any(|active| active.is(address, kind)));
    let result = tell(args, kind, if is_routed { ON_ROUTE } else { ONCE }, body);
    if !is_routed {
        ACTIVE.with(|all| all.borrow_mut().truncate(count));
    }
    Some(result)
}

/// Gives `body` the arguments of an event of .NET: those of the route it is of, or for one an application made, with a position in the tree of `root`,
/// arguments of their own. What is handled is taken from the event and written to it.
///
/// # Safety
/// The text of the event has the bytes its length says.
pub(crate) unsafe fn args_of<T>(event: &mut InputEvent, element: &Ref<Visual>, root: FerroHandle, body: impl FnOnce(&dyn IRoutedEventArgs) -> T) -> Option<T> {
    let known = ACTIVE.with(|all| all.borrow().iter().rev().find(|active| active.sequence == event.sequence).map(|active| active.args));
    let made;
    let args = match known {
        // SAFETY: the arguments of an event in the list live (`activate`).
        Some(args) => unsafe { &*args },
        None => {
            let source = object_of(event.source as FerroHandle);
            let root = object_of(root).and_then(|object| object.cast::<Visual>());
            // SAFETY: the caller's.
            made = unsafe { args_for(event, &element.cast::<Interactive>()?, root.as_ref()) }?;
            made.as_routed_event_args().set_source(source);
            &*made
        }
    };
    let routed = args.as_routed_event_args();
    routed.set_handled(event.handled & 1 != 0);
    let result = body(args);
    event.handled = i32::from(routed.handled());
    Some(result)
}

/// Calls .NET for an event outside its route: for a recognizer, which gets those of a pointer it captured without one.
pub(crate) fn deliver(data: *mut c_void, calls: &ManagedCallbacks, args: &dyn IRoutedEventArgs, kind: i32) {
    let address = address_of_args(args);
    let count = ACTIVE.with(|all| all.borrow().len());
    let is_routed = ACTIVE.with(|all| all.borrow().iter().any(|active| active.is(address, kind)));
    call(data, calls, args, kind, if is_routed { ON_ROUTE } else { ONCE });
    if !is_routed {
        ACTIVE.with(|all| all.borrow_mut().truncate(count));
    }
}

// ---- the route ----------------------------------------------------------------------------------

/// The phase of an event .NET is asked about on its route, that of the end of one, and of an event it is asked about once.
const ON_ROUTE: i32 = 1;
const FINISHED: i32 = 2;
const ONCE: i32 = 3;

fn call(data: *mut c_void, calls: &ManagedCallbacks, args: &dyn IRoutedEventArgs, kind: i32, phase: i32) {
    // SAFETY: .NET gave the function and the data; the event lives through the call.
    tell(args, kind, phase, |event| unsafe {
        // An exception ends the route for .NET. The controls of FerroUI finish theirs.
        if (*event).threw == 0 || phase >= FINISHED {
            (*event).threw |= i32::from((calls.input)(data, event) < 0);
        }
    });
}

/// Has `body` give .NET an event, and takes what it changed.
fn tell<T>(args: &dyn IRoutedEventArgs, kind: i32, phase: i32, body: impl FnOnce(*mut InputEvent) -> T) -> T {
    let event = active(args, kind);
    // SAFETY: the two sides have the event one after the other, on one thread; what is lent here ends before .NET is called.
    let before = unsafe {
        let event = &mut *event.get();
        (event.phase, event.route) = (phase, args.as_routed_event_args().route().bits());
        write(args, event);
        event.handled
    };
    let result = body(event.get());
    // SAFETY: as above, after the call.
    take(args, unsafe { &mut *event.get() }, before);
    result
}

/// Whether a handler stopped what an event announces; `None` for one that cannot be stopped.
fn canceled(args: &dyn IRoutedEventArgs) -> Option<bool> {
    if let Some(event) = args.downcast_ref::<CancelRoutedEventArgs>() {
        Some(event.cancel())
    } else if let Some(focus) = args.downcast_ref::<FocusChangingEventArgs>() {
        Some(focus.canceled())
    } else if let Some(scroll) = args.downcast_ref::<ScrollGestureEventArgs>() {
        Some(scroll.should_end_scroll_gesture())
    } else {
        args.downcast_ref::<DrawerClosingEventArgs>().map(DrawerClosingEventArgs::cancel)
    }
}

/// Writes for .NET what a handler may have changed.
fn write(args: &dyn IRoutedEventArgs, event: &mut InputEvent) {
    let canceled = canceled(args).unwrap_or(event.handled & 2 != 0);
    event.handled = i32::from(args.as_routed_event_args().handled()) | i32::from(canceled) << 1;
    if let Some(drag) = args.downcast_ref::<DragEventArgs>() {
        event.count = drag.drag_effects().bits();
    } else if let Some(request) = args.downcast_ref::<RequestBringIntoViewEventArgs>() {
        event.contact = values_of(request.target_rect());
    }
}

/// Gives the arguments what a handler of .NET changed; `before` is what `handled` was.
fn take(args: &dyn IRoutedEventArgs, event: &mut InputEvent, before: i32) {
    if (event.handled ^ before) & 1 != 0 {
        args.as_routed_event_args().set_handled(event.handled & 1 != 0);
    }
    if let Some(drag) = args.downcast_ref::<DragEventArgs>() {
        drag.set_drag_effects(DragDropEffects::from_bits_truncate(event.count));
    } else if let Some(request) = args.downcast_ref::<RequestBringIntoViewEventArgs>() {
        request.set_target_rect(rect_of(event));
    } else if let Some(focus) = args.downcast_ref::<FocusChangingEventArgs>().filter(|_| event.handled & 4 != 0) {
        // What a handler of .NET says is the handle of the element the focus goes to.
        let element = object_of(event.new_focus as FerroHandle).and_then(|object| object.cast::<InputElement>());
        if element != focus.new_focused_element() {
            focus.try_set_new_focused_element(element.as_ref());
        }
        event.new_focus = data_of_element(focus.new_focused_element().as_ref());
    }
    if (event.handled ^ before) & 2 == 0 {
        return;
    }
    let cancel = event.handled & 2 != 0;
    if let Some(event) = args.downcast_ref::<CancelRoutedEventArgs>() {
        event.set_cancel(cancel);
    } else if let Some(focus) = args.downcast_ref::<FocusChangingEventArgs>() {
        focus.try_cancel();
    } else if let Some(scroll) = args.downcast_ref::<ScrollGestureEventArgs>() {
        scroll.set_should_end_scroll_gesture(cancel);
    } else if let Some(closing) = args.downcast_ref::<DrawerClosingEventArgs>() {
        closing.set_cancel(cancel);
    }
}

fn values_of(rect: Rect) -> [f64; 4] {
    [rect.x, rect.y, rect.width, rect.height]
}

fn rect_of(event: &InputEvent) -> Rect {
    let [x, y, width, height] = event.contact;
    Rect::new(x, y, width, height)
}

/// An element of the route of an event .NET listens to.
pub(crate) fn route_step(target: &Interactive, args: &dyn IRoutedEventArgs, kind: i32) {
    let object: &FerroObject = target.upcast();
    let data = if heard(kind) & HEARS_CLASS != 0 {
        // A class handler: the objects FerroUI was not told of yet count too.
        if known_handle(object).is_none() {
            return;
        }
        data_of(object)
    } else if interest_of(object) & interest_bit(kind) != 0 {
        peer_data(object).unwrap_or(std::ptr::null_mut())
    } else {
        return;
    };
    if let Some(calls) = callbacks().filter(|_| !data.is_null()) {
        call(data, &calls, args, kind, 0);
    }
}

/// The end of the route of an event: .NET forgets its arguments, and runs what waits for the end.
pub(crate) fn route_finished(args: &dyn IRoutedEventArgs, kind: i32) {
    let routed = args.as_routed_event_args();
    let bubbles = routed.routed_event().is_some_and(|event| event.routing_strategies().contains(RoutingStrategies::BUBBLE));
    if routed.route() == RoutingStrategies::TUNNEL && bubbles {
        // The way up is still to come.
        return;
    }
    let address = address_of_args(args);
    let is_told = ACTIVE.with(|all| {
        all.borrow().iter().rev().find(|active| active.is(address, kind)).is_some_and(|active| active.sequence > 0)
    });
    // One .NET raised it forgets itself (`ferro_avalonia_input_raise`).
    if !is_told && heard(kind) & HEARS_END == 0 {
        return;
    }
    if let Some(calls) = callbacks() {
        // SAFETY: nobody has the event now (`call`).
        let source = unsafe { (*active(args, kind).get()).source };
        if !source.is_null() {
            call(source, &calls, args, kind, FINISHED);
        }
    }
    ACTIVE.with(|all| {
        let mut all = all.borrow_mut();
        // What is above it ended without saying so: its handler threw.
        let position = all.iter().rposition(|active| active.is(address, kind));
        if let Some(position) = position {
            // One .NET raised it takes away itself, with what its handlers said.
            let is_kept = all[position].sequence < 0;
            all.truncate(position + usize::from(is_kept));
        }
    });
}

/// A key goes down: .NET runs the key bindings around the element with the focus, where it has any, before those of FerroUI and before the event.
pub(crate) fn run_key_bindings(element: &Ref<InputElement>, args: &KeyEventArgs) {
    if heard(events::KEY_DOWN) & HEARS_KEYS == 0 {
        return;
    }
    let data = data_of((**element).upcast());
    if let Some(calls) = callbacks().filter(|_| !data.is_null()) {
        call(data, &calls, args, events::KEY_DOWN, 4);
    }
}

/// Calls the member of the .NET class that overrides the one of the event. False: there is no object.
pub(crate) fn overridden(this: &InputElement, args: &dyn IRoutedEventArgs, kind: i32) -> bool {
    let (Some(data), Some(calls)) = (peer_data(this.upcast()), callbacks()) else {
        return false;
    };
    if heard(kind) & FOLLOWED == 0 {
        hear(kind, 0);
    }
    call(data, &calls, args, kind, 1);
    true
}

/// `base.On…(e)`: the member of the FerroUI class of the element, for the event being routed. Returns
/// whether the event is handled after it, and before it what `handled` says. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_input_base(element: FerroHandle, kind: i32, sequence: i64, handled: bool) -> bool {
    let args = ACTIVE.with(|all| {
        all.borrow().iter().rev().find(|active| active.sequence == sequence && active.kind == kind).map(|active| active.args)
    });
    let (Some(args), Some(object)) = (args, object_of(element)) else {
        return handled;
    };
    let Some(input) = object.downcast_ref::<InputElement>() else {
        return handled;
    };
    // SAFETY: the event is in the list, so its route, which holds the arguments, is below this call.
    let args = unsafe { &*args };
    let routed = args.as_routed_event_args();
    if routed.handled() != handled {
        routed.set_handled(handled);
    }
    status_of(|| events::call_original(input, args, kind));
    routed.handled()
}

/// An event FerroUI has, for .NET, as long as the thread. Before .NET raises the event it looks whether anybody listens, on either side.
#[repr(C)]
pub struct FerroRoutedEvent {
    /// How many handlers of its own FerroUI has for the event.
    pub listeners: *const u32,
    /// The number of the event.
    pub number: i32,
    /// What .NET hears of the event (`how` of `ferro_avalonia_listen`); 0: FerroUI does not call .NET for it.
    pub heard: Cell<u32>,
}

/// What both sides know of an event.
fn shared(number: i32) -> Option<&'static FerroRoutedEvent> {
    let at = usize::try_from(number).ok()?;
    if let Some(known) = EVENTS.with(|all| all.borrow().get(at).copied().flatten()) {
        return Some(known);
    }
    let listeners = event_of(number)?.listeners().as_ptr().cast_const();
    let event: &'static FerroRoutedEvent = Box::leak(Box::new(FerroRoutedEvent { listeners, number, heard: Cell::new(0) }));
    EVENTS.with(|all| {
        let mut all = all.borrow_mut();
        if all.len() <= at {
            all.resize(at + 1, None);
        }
        all[at] = Some(event);
    });
    Some(event)
}

/// An event by its number.
fn event_of(number: i32) -> Option<RoutedEvent> {
    if number < PLAIN_EVENTS {
        return events::input_event(number);
    }
    PLAIN.with(|plain| plain.borrow().get((number - PLAIN_EVENTS) as usize).copied())
}

/// The events of FerroUI that .NET raises itself, of a change it hears.
const RAISED_IN_NET: [(&str, &str); 1] = [("ToggleButton", "IsCheckedChanged")];

/// Gives an event without a number of its own one.
fn plain_number(owner: &str, name: &str) -> Option<i32> {
    if RAISED_IN_NET.contains(&(owner, name)) {
        return None;
    }
    let event = events::plain_event(owner, name).or_else(|| ferroui_capi::routed_event_of(owner, name))?;
    PLAIN.with(|plain| {
        let mut plain = plain.borrow_mut();
        plain.push(event);
        Some(PLAIN_EVENTS + plain.len() as i32 - 1)
    })
}

/// The event `name` of the class `owner`; null where FerroUI has no such event. UI thread
/// only.
///
/// # Safety
/// `owner` and `name` have the UTF-8 bytes their lengths say.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_event_of(owner: *const u8, owner_length: i64, name: *const u8, name_length: i64) -> *const FerroRoutedEvent {
    // SAFETY: the caller's.
    let text = |data: *const u8, length: i64| unsafe { std::str::from_utf8(std::slice::from_raw_parts(data, length as usize)) };
    let (Ok(owner), Ok(name)) = (text(owner, owner_length), text(name, name_length)) else {
        return std::ptr::null();
    };
    let number = events::number_of(owner, name).or_else(|| plain_number(owner, name));
    number.and_then(shared).map_or(std::ptr::null(), std::ptr::from_ref)
}

/// What .NET hears of an event.
fn heard(number: i32) -> u32 {
    EVENTS.with(|all| all.borrow().get(number as usize).copied().flatten()).map_or(0, |event| event.heard.get())
}

/// The bit of an event in the interest of an element.
fn interest_bit(number: i32) -> u32 {
    1 << number.min(SHARED_INTEREST)
}

/// Has FerroUI tell .NET an event: with `how` 1 at the elements that say they hear it ([`ferro_avalonia_hears`]), with 2 at every element
/// of .NET, with 4 when its route is finished, and with 16 before the event of a key, for the key bindings. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_listen(number: i32, how: u32) {
    let Some((event, before)) = hear(number, how) else {
        return;
    };
    const HANDLES: u32 = HEARS_ELEMENTS | HEARS_CLASS;
    if how & HANDLES == 0 || before & HANDLES != 0 {
        return;
    }
    let routes = RoutingStrategies::DIRECT.union(RoutingStrategies::TUNNEL).union(RoutingStrategies::BUBBLE);
    event.add_class_handler_untyped(Interactive::TYPE, move |target, args| route_step(target, args, number), routes, true).detach();
    // The handler .NET has for its own listeners says nothing about those of FerroUI.
    event.listeners().set(event.listeners().get().saturating_sub(1));
}

/// Adds to what .NET hears of an event, and follows its routes to their end. Returns the event, and what .NET heard of it before.
fn hear(number: i32, how: u32) -> Option<(RoutedEvent, u32)> {
    let event = event_of(number)?;
    let heard = &shared(number)?.heard;
    let before = heard.replace(heard.get() | how | FOLLOWED);
    if before & FOLLOWED == 0 {
        event.route_finished().subscribe(move |args| route_finished(args, number)).detach();
    }
    Some((event, before))
}

/// Says whether an element has handlers of .NET for an event. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_hears(element: FerroHandle, number: i32, on: bool) -> FerroStatus {
    let Some(object) = object_of(element) else {
        return FERRO_BAD_HANDLE;
    };
    let bit = interest_bit(number);
    // Another event may need the bit several have.
    change_interest(&object, |interest| if on { interest | bit } else if number >= SHARED_INTEREST { interest } else { interest & !bit });
    if on {
        ferro_avalonia_listen(number, HEARS_ELEMENTS);
    }
    FERRO_OK
}

// ---- members and commands -----------------------------------------------------------------------

/// Calls the member of the .NET class that overrides one of `members`. False: there is no object.
pub(crate) fn overridden_member(object: &FerroObject, member: i32) -> bool {
    let (Some(data), Some(calls)) = (peer_data(object), callbacks()) else {
        return false;
    };
    // SAFETY: .NET gave the function and the data.
    unsafe { (calls.member)(data, member) };
    true
}

/// Asks the member of the .NET class that overrides one of `members` that answers (`asks`). `None`: there is no object.
pub(crate) fn asked_member(object: &FerroObject, member: i32) -> Option<bool> {
    let (data, calls) = peer_data(object).zip(callbacks())?;
    // SAFETY: .NET gave the function and the data.
    Some(unsafe { (calls.member_is)(data, member) })
}

/// What the FerroUI class of an element answers for one of `members` that answers: `base.` of an override, or the member itself where nothing
/// overrides it. False for an element without the member. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_member_is(element: FerroHandle, member: i32) -> bool {
    let mut answer = false;
    if let Some(object) = object_of(element) {
        status_of(|| answer = events::member_is(&object, member));
    }
    answer
}

/// Tells .NET an event that has one number, which is above the one of the event.
pub(crate) fn signal_with(object: &Ref<FerroObject>, member: i32) -> impl Fn(i32) + 'static {
    let weak = object.downgrade();
    move |value| {
        if let Some(object) = weak.upgrade() {
            overridden_member(&object, member | value << 16);
        }
    }
}

/// Tells .NET an event without arguments of an object, by its number in `members`.
pub(crate) fn signal(object: &Ref<FerroObject>, member: i32) -> impl Fn() + 'static {
    let weak = object.downgrade();
    move || {
        if let Some(object) = weak.upgrade() {
            overridden_member(&object, member);
        }
    }
}

/// As [`overridden_member`], for a member that takes values both sides have in the same form, or changes the first of them in its place.
#[cfg(any(feature = "color-picker", feature = "opengl"))]
pub(crate) fn overridden_with<T: Copy, const N: usize>(object: &FerroObject, member: i32, values: &mut [T; N]) -> bool {
    const { assert!(size_of::<[T; N]>() <= 4 * size_of::<f64>()) };
    let (Some(data), Some(calls)) = (peer_data(object), callbacks()) else { return false };
    let mut room = [0f64; 4];
    let place = room.as_mut_ptr().cast::<[T; N]>();
    // SAFETY: .NET gave the function and the data; the room has the size of the values, and .NET leaves values of the same form there.
    unsafe {
        place.write_unaligned(*values);
        (calls.member_with)(data, member, room.as_mut_ptr());
        *values = place.read_unaligned();
    }
    true
}

/// A value a member takes or answers with, in the room of four numbers its call has (`given` and `answers` in `members`): at the start of a number, in
/// the form .NET has it in, except that a value there may be none of has a number before it that says whether there is one.
pub(crate) trait Laid: Sized {
    /// How many numbers it has.
    const NUMBERS: usize;
    fn lay(self, room: &mut [f64]);
    fn taken(room: &[f64]) -> Self;
}

impl Laid for f64 {
    const NUMBERS: usize = 1;
    fn lay(self, room: &mut [f64]) {
        room[0] = self;
    }
    fn taken(room: &[f64]) -> Self {
        room[0]
    }
}

impl Laid for bool {
    const NUMBERS: usize = 1;
    fn lay(self, room: &mut [f64]) {
        room[0] = f64::from_bits(self.into());
    }
    fn taken(room: &[f64]) -> Self {
        // .NET writes its one byte.
        room[0].to_bits() as u8 != 0
    }
}

impl Laid for i32 {
    const NUMBERS: usize = 1;
    fn lay(self, room: &mut [f64]) {
        room[0] = f64::from_bits(u64::from(self as u32));
    }
    fn taken(room: &[f64]) -> Self {
        room[0].to_bits() as i32
    }
}

impl Laid for ferroui_controls::NavigationType {
    const NUMBERS: usize = 1;
    fn lay(self, room: &mut [f64]) {
        (self as i32).lay(room);
    }
    /// A number that is none of them is what a page is updated with by those who do not say it.
    fn taken(room: &[f64]) -> Self {
        ferroui_capi_controls::enums::navigation_type_from(i32::taken(room)).unwrap_or(ferroui_controls::NavigationType::Replace)
    }
}

impl Laid for ferroui_base::Point {
    const NUMBERS: usize = 2;
    fn lay(self, room: &mut [f64]) {
        (room[0], room[1]) = (self.x(), self.y());
    }
    fn taken(room: &[f64]) -> Self {
        ferroui_base::Point::new(room[0], room[1])
    }
}

impl Laid for ferroui_base::utilities::Decimal {
    const NUMBERS: usize = 2;
    fn lay(self, room: &mut [f64]) {
        let (first, second) = crate::slots::ManagedDecimal::of(&self).halves();
        (room[0], room[1]) = (f64::from_bits(first as u64), f64::from_bits(second as u64));
    }
    fn taken(room: &[f64]) -> Self {
        crate::slots::ManagedDecimal::of_halves(room[0].to_bits() as i64, room[1].to_bits() as i64).value()
    }
}

impl<T: Laid> Laid for Option<T> {
    const NUMBERS: usize = 1 + T::NUMBERS;
    fn lay(self, room: &mut [f64]) {
        room[0] = if self.is_some() { 1.0 } else { 0.0 };
        if let Some(value) = self {
            value.lay(&mut room[1..]);
        }
    }
    fn taken(room: &[f64]) -> Self {
        (room[0] != 0.0).then(|| T::taken(&room[1..]))
    }
}

impl Laid for () {
    const NUMBERS: usize = 0;
    fn lay(self, _room: &mut [f64]) {}
    fn taken(_room: &[f64]) -> Self {}
}

impl<A: Laid> Laid for (A,) {
    const NUMBERS: usize = A::NUMBERS;
    fn lay(self, room: &mut [f64]) {
        self.0.lay(room);
    }
    fn taken(room: &[f64]) -> Self {
        (A::taken(room),)
    }
}

impl<A: Laid, B: Laid> Laid for (A, B) {
    const NUMBERS: usize = A::NUMBERS + B::NUMBERS;
    fn lay(self, room: &mut [f64]) {
        self.0.lay(room);
        self.1.lay(&mut room[A::NUMBERS..]);
    }
    fn taken(room: &[f64]) -> Self {
        (A::taken(room), B::taken(&room[A::NUMBERS..]))
    }
}

/// The numbers the room of a call has.
const ROOM: usize = 4;

/// As [`asked_member`], for a member that takes values or answers with one that is no `bool` (`given` and `answers` in `members`). `None`: there is no object.
pub(crate) fn asked_with<G: Laid, A: Laid>(object: &FerroObject, member: i32, given: G) -> Option<A> {
    const { assert!(G::NUMBERS <= ROOM && A::NUMBERS <= ROOM) };
    let (data, calls) = peer_data(object).zip(callbacks())?;
    let mut room = [0f64; ROOM];
    given.lay(&mut room);
    // SAFETY: .NET gave the function and the data, and reads and writes no more than the room.
    unsafe { (calls.member_with)(data, member, room.as_mut_ptr()) };
    Some(A::taken(&room))
}

/// Has the FerroUI class of an element do a member that takes values or answers with one, for .NET: what `asked_with` asks, the other way.
///
/// # Safety
/// `room` has the four numbers of a call, with what the member takes.
pub(crate) unsafe fn answer_with<G: Laid, A: Laid>(room: *mut c_void, call: impl FnOnce(G) -> A) {
    const { assert!(G::NUMBERS <= ROOM && A::NUMBERS <= ROOM) };
    // SAFETY: the caller's; .NET waits for the answer, so nobody else has the room meanwhile. It lies on its stack, where a number is.
    let mut numbers = unsafe { room.cast::<[f64; ROOM]>().read_unaligned() };
    call(G::taken(&numbers)).lay(&mut numbers);
    // SAFETY: as above.
    unsafe { room.cast::<[f64; ROOM]>().write_unaligned(numbers) };
}

/// Tells .NET an event with values of an object, by its number in `members`.
#[cfg(feature = "color-picker")]
pub(crate) fn signal_values<T: Copy, const N: usize>(object: &Ref<FerroObject>, member: i32) -> impl Fn([T; N]) + 'static {
    let weak = object.downgrade();
    move |mut values| {
        if let Some(object) = weak.upgrade() {
            overridden_with(&object, member, &mut values);
        }
    }
}

/// `base.` of an override of one of `members`, or the member itself where nothing overrides it. UI thread
/// only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_member(element: FerroHandle, member: i32) -> FerroStatus {
    let Some(object) = object_of(element) else {
        return FERRO_BAD_HANDLE;
    };
    let mut known = false;
    let status = status_of(|| known = events::call_member(&object, member));
    if status == FERRO_OK && !known { not_supported("the element has no such member") } else { status }
}

/// [`ferro_avalonia_member`] for a member that changes a value in its place, or takes and answers with values. UI thread only.
///
/// # Safety
/// `value` is a value of the type the member takes, or room for four numbers with what it takes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_member_with(element: FerroHandle, member: i32, value: *mut c_void) -> FerroStatus {
    let Some(object) = object_of(element) else {
        return FERRO_BAD_HANDLE;
    };
    let mut known = false;
    // SAFETY: the caller's.
    let status = status_of(|| known = unsafe { events::call_member_with(&object, member, value) });
    if status == FERRO_OK && !known { not_supported("the element has no such member") } else { status }
}

/// What is called when the state of a command changes, with the number it is forgotten by.
type CommandListeners = Vec<(u64, Rc<dyn Fn()>)>;

/// The command of an element whose command is one of .NET.
struct ManagedCommand {
    element: WeakRef<FerroObject>,
    changed: RefCell<CommandListeners>,
    next: Cell<u64>,
}

impl ManagedCommand {
    fn ask(&self, execute: bool) -> bool {
        let Some(element) = self.element.upgrade() else {
            return false;
        };
        let data = data_of(&element);
        // SAFETY: .NET gave the function and the data.
        callbacks().filter(|_| !data.is_null()).is_some_and(|calls| unsafe { (calls.command)(data, execute) })
    }
}

/// The command as FerroUI holds it: its handlers are found through it.
#[derive(Clone)]
struct SharedCommand(Rc<ManagedCommand>);

impl ICommand for SharedCommand {
    fn can_execute(&self, _parameter: Option<&BoxedValue>) -> bool {
        self.0.ask(false)
    }
    fn execute(&self, _parameter: Option<&BoxedValue>) {
        self.0.ask(true);
    }
    fn can_execute_changed(&self, handler: Rc<dyn Fn()>) -> Subscription {
        let id = self.0.next.get();
        self.0.next.set(id + 1);
        self.0.changed.borrow_mut().push((id, handler));
        let command = Rc::downgrade(&self.0);
        Subscription::new(Disposable::create(move || {
            if let Some(command) = command.upgrade() {
                let removed = {
                    let mut handlers = command.changed.borrow_mut();
                    handlers.iter().position(|(known, _)| *known == id).map(|position| handlers.remove(position))
                };
                drop(removed);
            }
        }))
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
}

/// Gives an element a command of .NET, or takes it away. With the command it has, the command says that
/// whether it can run changed. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_command(element: FerroHandle, has_command: bool) -> FerroStatus {
    let Some(object) = object_of(element) else {
        return FERRO_BAD_HANDLE;
    };
    let current = command_of(&object);
    let Some(current) = current else {
        return FERRO_TYPE_MISMATCH;
    };
    status_of(|| match (current, has_command) {
        (Some(command), true) => {
            let shared = command.as_any().and_then(|any| any.downcast_ref::<SharedCommand>()).cloned();
            let handlers: Vec<Rc<dyn Fn()>> =
                shared.map(|shared| shared.0.changed.borrow().iter().map(|(_, handler)| handler.clone()).collect()).unwrap_or_default();
            for handler in handlers {
                handler();
            }
        }
        (None, true) => {
            let command = ManagedCommand { element: object.downgrade(), changed: RefCell::new(Vec::new()), next: Cell::new(0) };
            set_command(&object, Some(Rc::new(SharedCommand(Rc::new(command)))));
        }
        (_, false) => set_command(&object, None),
    })
}

/// The command of an element that has one; the outer `None`: its class has no command.
fn command_of(object: &FerroObject) -> Option<Option<Rc<dyn ICommand>>> {
    if let Some(button) = object.downcast_ref::<Button>() {
        return Some(button.command());
    }
    if let Some(item) = object.downcast_ref::<MenuItem>() {
        return Some(item.command());
    }
    if let Some(item) = object.downcast_ref::<NativeMenuItem>() {
        return Some(item.command());
    }
    if let Some(icon) = object.downcast_ref::<TrayIcon>() {
        return Some(icon.command());
    }
    object.downcast_ref::<SplitButton>().map(SplitButton::command)
}

fn set_command(object: &FerroObject, command: Option<Rc<dyn ICommand>>) {
    if let Some(button) = object.downcast_ref::<Button>() {
        button.set_command(command);
    } else if let Some(item) = object.downcast_ref::<MenuItem>() {
        item.set_command(command);
    } else if let Some(item) = object.downcast_ref::<NativeMenuItem>() {
        item.set_command(command);
    } else if let Some(icon) = object.downcast_ref::<TrayIcon>() {
        icon.set_command(command);
    } else if let Some(button) = object.downcast_ref::<SplitButton>() {
        button.set_command(command);
    }
}

// ---- events .NET raises -------------------------------------------------------------------------

fn pointer_type(value: i32) -> PointerType {
    match value {
        1 => PointerType::Touch,
        2 => PointerType::Pen,
        _ => PointerType::Mouse,
    }
}

fn mouse_button(value: i32) -> MouseButton {
    match value {
        1 => MouseButton::Left,
        2 => MouseButton::Right,
        3 => MouseButton::Middle,
        4 => MouseButton::XButton1,
        5 => MouseButton::XButton2,
        _ => MouseButton::None,
    }
}

fn navigation_method(value: i32) -> NavigationMethod {
    match value {
        1 => NavigationMethod::Tab,
        2 => NavigationMethod::Directional,
        3 => NavigationMethod::Pointer,
        _ => NavigationMethod::Unspecified,
    }
}

/// The pointer of an event .NET raises: the one with its number, or a new one.
pub(crate) fn pointer_for(event: &InputEvent) -> Rc<dyn IPointer> {
    pointer_with(event.pointer).unwrap_or_else(|| {
        let pointer: Rc<dyn IPointer> = Pointer::new(event.pointer, pointer_type(event.pointer_type), event.is_primary != 0);
        remember_pointer(&pointer);
        OWN_POINTERS.with(|own| own.borrow_mut().push(pointer.clone()));
        pointer
    })
}

unsafe fn text_for(event: &InputEvent) -> Option<String> {
    let length = usize::try_from(event.text_length).ok().filter(|_| !event.text.is_null())?;
    // SAFETY: the caller's: `text` has `text_length` bytes.
    Some(String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(event.text, length) }).into_owned())
}

fn pull_direction(value: i32) -> PullDirection {
    match value {
        1 => PullDirection::BottomToTop,
        2 => PullDirection::LeftToRight,
        3 => PullDirection::RightToLeft,
        _ => PullDirection::TopToBottom,
    }
}

/// The arguments of an event of .NET. Those of a class only FerroUI makes are the plain ones: its own handlers leave them alone, and those
/// of .NET get what .NET raised.
///
/// # Safety
/// The text of the event has the bytes its length says.
unsafe fn args_for(event: &InputEvent, element: &Ref<Interactive>, root: Option<&Ref<Visual>>) -> Option<Box<dyn IRoutedEventArgs>> {
    let known = event_of(event.kind)?;
    let source = || Some(element.clone().upcast::<FerroObject>());
    let modifiers = KeyModifiers::from_bits_truncate(event.modifiers);
    // An element of .NET, by its handle.
    let element_of = |handle: *mut c_void| object_of(handle as FerroHandle).and_then(|object| object.cast::<InputElement>());
    let (delta, place) = (Vector::new(event.delta_x, event.delta_y), Vector::new(event.x, event.y));
    // The position is one in the root of the tree of the element .NET names, whatever that element is and wherever it moves to.
    let pointed = || {
        let visual: &Visual = (**element).upcast();
        let observer = root.cloned().or_else(|| visual.visual_root()).unwrap_or_else(|| element.clone().upcast());
        (pointer_for(event), observer, Point::new(event.x, event.y), event.properties.into_rust().unwrap_or_default())
    };
    let pointer_args = || {
        let (pointer, observer, position, properties) = pointed();
        PointerEventArgs::new(Some(&known), source(), pointer, Some(&*observer), position, event.timestamp, properties, modifiers)
    };
    Some(if known.event_args_is::<KeyEventArgs>() {
        let mut args = KeyEventArgs::new();
        args.set_routed_event(Some(&known));
        args.key = Key::from_value(event.key).unwrap_or_default();
        args.physical_key = PhysicalKey::from_value(event.physical_key).unwrap_or_default();
        args.key_modifiers = modifiers;
        args.key_device_type = match event.device {
            1 => KeyDeviceType::Gamepad,
            2 => KeyDeviceType::Remote,
            _ => KeyDeviceType::Keyboard,
        };
        // SAFETY: the caller's.
        args.key_symbol = unsafe { text_for(event) };
        Box::new(args)
    } else if known.event_args_is::<TextInputEventArgs>() {
        let mut args = TextInputEventArgs::new();
        args.set_routed_event(Some(&known));
        // SAFETY: the caller's.
        args.text = unsafe { text_for(event) };
        Box::new(args)
    } else if known.event_args_is::<PointerPressedEventArgs>() {
        let (pointer, observer, position, properties) = pointed();
        Box::new(PointerPressedEventArgs::new(source(), pointer, &observer, position, event.timestamp, properties, modifiers, event.count))
    } else if known.event_args_is::<PointerReleasedEventArgs>() {
        let (pointer, observer, position, properties) = pointed();
        Box::new(PointerReleasedEventArgs::new(source(), pointer, &observer, position, event.timestamp, properties, modifiers, mouse_button(event.button)))
    } else if known.event_args_is::<PointerWheelEventArgs>() {
        let (pointer, observer, position, properties) = pointed();
        Box::new(PointerWheelEventArgs::new(source(), pointer, &observer, position, event.timestamp, properties, modifiers, delta))
    } else if known.event_args_is::<PointerDeltaEventArgs>() {
        let (pointer, observer, position, properties) = pointed();
        Box::new(PointerDeltaEventArgs::new(Some(&known), source(), pointer, &observer, position, event.timestamp, properties, modifiers, delta))
    } else if known.event_args_is::<PointerEventArgs>() {
        // After the classes derived from it, for which it is true as well.
        Box::new(pointer_args())
    } else if known.event_args_is::<PointerCaptureLostEventArgs>() {
        Box::new(PointerCaptureLostEventArgs::new(source(), pointer_for(event)))
    } else if known.event_args_is::<TappedEventArgs>() {
        Box::new(TappedEventArgs::new(Some(&known), &pointer_args()))
    } else if known.event_args_is::<ContextRequestedEventArgs>() {
        Box::new(if event.has_position != 0 { ContextRequestedEventArgs::from_pointer_event_args(&pointer_args()) } else { ContextRequestedEventArgs::new() })
    } else if known.event_args_is::<FocusChangedEventArgs>() {
        let mut args = FocusChangedEventArgs::new(&known);
        (args.old_focused_element, args.new_focused_element) = (element_of(event.old_focus), element_of(event.new_focus));
        (args.navigation_method, args.key_modifiers) = (navigation_method(event.count), modifiers);
        Box::new(args)
    } else if known.event_args_is::<FocusChangingEventArgs>() {
        let mut args = FocusChangingEventArgs::new(&known);
        args.old_focused_element = element_of(event.old_focus);
        (args.navigation_method, args.key_modifiers) = (navigation_method(event.count), modifiers);
        Box::new(args)
    } else if known.event_args_is::<VectorEventArgs>() {
        let mut args = VectorEventArgs::new();
        args.set_routed_event(Some(&known));
        args.vector = place;
        Box::new(args)
    } else if known.event_args_is::<SpinEventArgs>() {
        let direction = if event.count == 0 { SpinDirection::Increase } else { SpinDirection::Decrease };
        Box::new(SpinEventArgs::with_event_and_mouse_wheel(Some(&known), direction, event.button != 0))
    } else if known.event_args_is::<SizeChangedEventArgs>() {
        let (before, now) = (Size::new(event.x, event.y), Size::new(event.delta_x, event.delta_y));
        Box::new(SizeChangedEventArgs::new(&known, source(), before, now))
    } else if known.event_args_is::<TransitionCompletedEventArgs>() {
        // The contents are in the arguments .NET made, which its handlers get; FerroUI has no handler that reads them.
        Box::new(TransitionCompletedEventArgs::new(None, None, event.count != 0))
    } else if known.event_args_is::<RefreshRequestedEventArgs>() {
        let deferral = opaque::get_rc::<RefreshCompletionDeferral>(event.transfer as FerroHandle);
        Box::new(RefreshRequestedEventArgs::with_deferral(deferral.unwrap_or_else(|_| RefreshCompletionDeferral::from_action(None)), Some(&known)))
    } else if known.event_args_is::<SwipeGestureEventArgs>() {
        Box::new(SwipeGestureEventArgs::new(event.count, delta, place))
    } else if known.event_args_is::<SwipeGestureEndedEventArgs>() {
        Box::new(SwipeGestureEndedEventArgs::new(event.count, place))
    } else if known.event_args_is::<PinchEventArgs>() {
        Box::new(PinchEventArgs::with_angle(event.contact[0], Point::new(event.x, event.y), event.contact[1], event.contact[2]))
    } else if known.event_args_is::<PinchEndedEventArgs>() {
        Box::new(PinchEndedEventArgs::new())
    } else if known.event_args_is::<PullGestureEventArgs>() {
        Box::new(PullGestureEventArgs::new(event.count, delta, pull_direction(event.button)))
    } else if known.event_args_is::<PullGestureEndedEventArgs>() {
        Box::new(PullGestureEndedEventArgs::new(event.count, pull_direction(event.button)))
    } else if known.event_args_is::<ScrollGestureEventArgs>() {
        Box::new(ScrollGestureEventArgs::new(event.count, delta))
    } else if known.event_args_is::<ScrollGestureEndedEventArgs>() {
        Box::new(ScrollGestureEndedEventArgs::new(event.count))
    } else if known.event_args_is::<ScrollGestureInertiaStartingEventArgs>() {
        Box::new(ScrollGestureInertiaStartingEventArgs::new(event.count, delta))
    } else if known.event_args_is::<RequestBringIntoViewEventArgs>() {
        let mut request = RequestBringIntoViewEventArgs::with_event(&known);
        request.target_object = object_of(event.new_focus as FerroHandle).and_then(|object| object.cast::<Visual>());
        Box::new(request)
    } else if known.event_args_is::<TextChangedEventArgs>() {
        Box::new(TextChangedEventArgs::with_event(&known))
    } else if known.event_args_is::<TextChangingEventArgs>() {
        Box::new(TextChangingEventArgs::with_event(&known))
    } else if known.event_args_is::<CancelRoutedEventArgs>() {
        Box::new(CancelRoutedEventArgs::with_event(&known))
    } else {
        Box::new(RoutedEventArgs::with_event(&known))
    })
}

/// The press `event` of .NET on `element`.
///
/// # Safety
/// The text of the event has the bytes its length says.
pub(crate) unsafe fn press_of(element: FerroHandle, event: &InputEvent, root: FerroHandle) -> Option<Box<dyn IRoutedEventArgs>> {
    let target = object_of(element)?.cast::<Interactive>()?;
    let root = object_of(root).and_then(|object| object.cast::<Visual>());
    // SAFETY: the caller's.
    unsafe { args_for(&InputEvent { kind: events::POINTER_PRESSED, ..*event }, &target, root.as_ref()) }
}

/// Routes an event .NET raises on an element, and gives it its `sequence`, a negative one; .NET finds its arguments by its `place`. `root` is an element of the tree its position is one of the root of, 0 for the tree of the element. [`FERRO_NOT_SUPPORTED`](ferroui_capi::FERRO_NOT_SUPPORTED): only
/// FerroUI raises the event. UI thread only.
///
/// # Safety
/// `event` points to an event whose text lives through the call.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_input_raise(element: FerroHandle, event: *mut InputEvent, root: FerroHandle) -> FerroStatus {
    if event.is_null() {
        return FERRO_NULL_POINTER;
    }
    // SAFETY: the caller's.
    let event = unsafe { &mut *event };
    event.sequence = -next_sequence();
    let Some(object) = object_of(element) else {
        return FERRO_BAD_HANDLE;
    };
    // A recognizer gets the events of the pointer it captured, which are those of its element.
    let recognizer = object.downcast_ref::<GestureRecognizer>();
    let element = recognizer.map_or_else(|| object.cast::<Interactive>(), |recognizer| recognizer.target().map(|target| target.upcast()));
    let Some(target) = element else {
        return FERRO_TYPE_MISMATCH;
    };
    let root = object_of(root).and_then(|object| object.cast::<Visual>());
    // SAFETY: the caller's.
    let Some(args) = (unsafe { args_for(event, &target, root.as_ref()) }) else {
        return not_supported("only FerroUI raises this event");
    };
    take(&*args, event, 0);
    // .NET has the elements of the focus in its own arguments: the handles are for this side.
    let routed = activate(&*args, InputEvent { source: data_of(&object), old_focus: std::ptr::null_mut(), new_focus: std::ptr::null_mut(), ..*event });
    let mut is_known = true;
    let status = status_of(|| match recognizer {
        Some(recognizer) => is_known = crate::managed_gestures::give(recognizer, &*args),
        None => target.raise_event(&*args),
    });
    let address = address_of_args(&*args);
    ACTIVE.with(|all| {
        let mut all = all.borrow_mut();
        if let Some(position) = all.iter().rposition(|active| active.address == address) {
            all.truncate(position);
        }
    });
    // SAFETY: the route is over: nobody else has the event.
    let last = unsafe { &*routed.get() };
    (event.handled, event.count, event.contact) = (last.handled, last.count, last.contact);
    write(&*args, event);
    if is_known { status } else { not_supported("the recognizer does not take this event") }
}

// ---- pointers and focus -------------------------------------------------------------------------

/// A point a pointer was at.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FerroPointerPoint {
    /// Where, in the element that was asked for.
    pub x: f64,
    pub y: f64,
    /// What the pointer was like there.
    pub properties: FerroBasePointerPointProperties,
}

/// All points of a pointer since the event before, for the event with the number `sequence` while it is routed: those the platform put
/// together into one event, and the one of the event last. They are places in `relative_to`, for 0 in the root of the event. [`FERRO_NOT_SUPPORTED`](ferroui_capi::FERRO_NOT_SUPPORTED):
/// there is no such event of a pointer. UI thread only.
///
/// # Safety
/// `out` is writable; `ferro_slice_release` gives the points back.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_pointer_points(sequence: i64, relative_to: FerroHandle, out: *mut FerroSlice) -> FerroStatus {
    let relative_to = object_of(relative_to).and_then(|object| object.cast::<Visual>());
    let mut points = None;
    let status = status_of(|| {
        active_args(sequence, |args| {
            let relative_to = relative_to.clone().or_else(|| root_of_net(args));
            points = args.downcast_ref::<PointerEventArgs>().map(|args| args.get_intermediate_points(relative_to.as_deref()));
        });
    });
    if status != FERRO_OK {
        return status;
    }
    let Some(points) = points else {
        return not_supported("there is no event of a pointer with this number");
    };
    let item = |point: &PointerPoint| FerroPointerPoint { x: point.position.x, y: point.position.y, properties: FerroBasePointerPointProperties::from_rust(&point.properties) };
    // SAFETY: the caller's.
    unsafe { give(points.iter().map(item).collect(), out) }
}

/// Captures a pointer to an element; 0: releases it, and forgets one .NET made. Whether another element has the pointer after it, itself or through
/// one of its recognizers, which the platform of the pointer has to know. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_pointer_capture(pointer: i32, kind: i32, is_primary: bool, element: FerroHandle) -> bool {
    let pointer = pointer_for(&InputEvent { pointer, pointer_type: kind, is_primary: i32::from(is_primary), ..empty_event() });
    let element = object_of(element).and_then(|object| object.cast::<InputElement>());
    let holder = || {
        let recognizer = pointer.as_any().downcast_ref::<Pointer>().and_then(Pointer::captured_gesture_recognizer);
        recognizer.and_then(|recognizer| recognizer.target()).or_else(|| pointer.captured())
    };
    let before = holder();
    status_of(|| pointer.capture(element.as_ref()));
    if element.is_none() {
        forget(pointer.id());
    }
    holder() != before
}

/// The .NET object a pointer is captured to, null for none. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_pointer_captured(pointer: i32) -> *mut c_void {
    data_of_element(pointer_with(pointer).and_then(|pointer| pointer.captured()).as_ref())
}

/// Whether the gestures leave a pointer alone until it is released; `skip` changes that, but for -1. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_pointer_skip_gestures(pointer: i32, skip: i32) -> bool {
    pointer_with(pointer).as_ref().and_then(|pointer| pointer.as_any().downcast_ref::<Pointer>()).is_some_and(|pointer| {
        if skip >= 0 {
            pointer.set_is_gesture_recognition_skipped(skip != 0);
        }
        pointer.is_gesture_recognition_skipped()
    })
}

/// The pointer is gone: nobody has it any more, and nobody can capture it again. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_pointer_release(pointer: i32) {
    if let Some(known) = pointer_with(pointer) {
        status_of(|| {
            if let Some(pointer) = known.as_any().downcast_ref::<Pointer>() {
                pointer.dispose();
            }
        });
    }
    forget(pointer);
}

/// Forgets a pointer .NET made.
fn forget(pointer: i32) {
    let own = OWN_POINTERS.with(|own| {
        let mut own = own.borrow_mut();
        let position = own.iter().position(|known| known.id() == pointer)?;
        Some(own.swap_remove(position))
    });
    drop(own);
}

/// Focuses an element; 0: gives the focus back to the root. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_focus(element: FerroHandle, method: i32, modifiers: i32) -> bool {
    let modifiers = KeyModifiers::from_bits_truncate(modifiers);
    let mut focused = false;
    if element == 0 {
        status_of(|| {
            let manager = KeyboardDevice::instance().and_then(|keyboard| keyboard.focused_element());
            if let Some(manager) = manager.and_then(|element| FocusManager::get_focus_manager(&element)) {
                focused = manager.focus(None, navigation_method(method), modifiers);
            }
        });
        return focused;
    }
    if let Some(element) = object_of(element).and_then(|object| object.cast::<InputElement>()) {
        status_of(|| focused = element.focus_with(navigation_method(method), modifiers));
    }
    focused
}

/// The .NET object of the element the pointer is over in the window of `element`, null for none. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_pointer_over(element: FerroHandle) -> *mut c_void {
    let _leaf = leaf();
    let source = object_of(element).and_then(|object| object.cast::<InputElement>()).and_then(|element| element.presentation_source());
    data_of_element(source.and_then(|source| source.input_root().pointer_over_element()).as_ref())
}

/// Makes the options of a search for the next element to focus (`FindNextElementOptions`), for one call of the C functions of the focus manager: the
/// element it begins at and its root, 0 for those of the manager, where it does not look, where the element should be with `has_hint`, and how it
/// ranks what it finds, negative for the way of the elements. The caller releases the handle. UI thread only.
///
/// # Safety
/// `out` is writable.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn ferro_avalonia_focus_options(
    focused_element: FerroHandle, search_root: FerroHandle, exclusion: FerroBaseRect, has_hint: bool, hint: FerroBaseRect, strategy: i32, ignore_occlusivity: bool, out: *mut FerroHandle,
) -> FerroStatus {
    let element = |handle| object_of(handle).and_then(|object| object.cast::<InputElement>());
    let rect = |rect: FerroBaseRect| Rect::new(rect.x, rect.y, rect.width, rect.height);
    let options = FindNextElementOptions {
        focused_element: element(focused_element),
        search_root: element(search_root),
        exclusion_rect: rect(exclusion),
        focus_hint_rectangle: has_hint.then(|| rect(hint)),
        navigation_strategy_override: xy_strategy(strategy),
        ignore_occlusivity,
    };
    // SAFETY: the caller's.
    unsafe { out.write(ferroui_capi_base::opaque::insert::<FindNextElementOptions>(options)) };
    FERRO_OK
}

fn xy_strategy(value: i32) -> Option<XYFocusNavigationStrategy> {
    use XYFocusNavigationStrategy::*;
    [Auto, Projection, NavigationDirectionDistance, RectilinearDistance].get(usize::try_from(value).ok()?).copied()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// What a value is after it lay in a room, among the numbers it had.
    fn laid<T: Laid>(value: T) -> (T, [f64; ROOM]) {
        let mut room = [0f64; ROOM];
        value.lay(&mut room);
        (T::taken(&room), room)
    }

    /// Each value a member takes or answers with is what it was after it lay in the room of its call, each at its place.
    #[test]
    fn a_value_is_the_same_after_its_room() {
        use ferroui_base::utilities::Decimal;
        let number = Decimal::from_parts(12345, 3, true);
        assert_eq!(laid(number).0, number);
        assert_eq!(laid(Some(number)).0, Some(number));
        assert_eq!(laid(None::<Decimal>).0, None);
        assert_eq!(laid((1.5, -2.5)), ((1.5, -2.5), [1.5, -2.5, 0.0, 0.0]));
        assert_eq!(laid((ferroui_base::Point::new(3.0, 4.0),)).1, [3.0, 4.0, 0.0, 0.0]);
        assert_eq!((laid(true).0, laid(false).0, laid(-7).0), (true, false, -7));
        assert_eq!(laid(ferroui_controls::NavigationType::Pop).0 as i32, ferroui_controls::NavigationType::Pop as i32);
    }

    /// A `bool` .NET wrote is one byte in the number: what stood in the others before does not count.
    #[test]
    fn a_bool_is_one_byte_of_its_number() {
        assert!(!bool::taken(&[f64::from_bits(0xFF00)]));
        assert!(bool::taken(&[f64::from_bits(0xFF01)]));
    }

    /// The arguments made for an event of .NET have the class the event says, for each event FerroUI has a number for: its class handlers
    /// take them. Needs the UI thread: called by `tests::on_the_ui_thread` of the crate.
    pub(crate) fn an_event_gets_the_arguments_of_its_class() {
        let button: Ref<Interactive> = ferroui_controls::Button::new().upcast();
        // Nobody but FerroUI makes the arguments of a holding: their constructor is not public. No class of FerroUI hears a drag, so one raised by
        // .NET is only for handlers of .NET, which get the arguments it made.
        let others = [events::HOLDING, events::DRAG_ENTER, events::DRAG_OVER, events::DRAG_LEAVE, events::DROP];
        let gestures = ["Pinch", "PinchEnded", "PullGesture", "PullGestureEnded", "ScrollGesture", "ScrollGestureEnded", "ScrollGestureInertiaStarting", "SwipeGesture", "SwipeGestureEnded"];
        let named = [("SplitView", "PaneClosing"), ("TextBox", "TextChanged"), ("TextBox", "TextChanging"), ("Expander", "Expanding"), ("Button", "Click"), ("RefreshVisualizer", "RefreshRequested")];
        let named = gestures.map(|name| ("InputElement", name)).into_iter().chain(named).map(|(owner, name)| plain_number(owner, name).unwrap_or_else(|| panic!("no {name}")));
        for kind in (0..=events::SIZE_CHANGED).filter(|kind| !others.contains(kind)).chain(named) {
            let known = event_of(kind).unwrap();
            // SAFETY: the event has no text.
            let args = unsafe { args_for(&InputEvent { kind, sequence: -1, ..empty_event() }, &button, None) }.unwrap();
            assert!(args.query_args(known.event_args_type()).is_some(), "{} has arguments of another class", known.name());
        }
    }

    /// A move gives all points the platform put together into it, in the element that is asked for, and none once its route is over. Needs the UI thread.
    pub(crate) fn a_move_gives_all_its_points() {
        let button: Ref<Interactive> = ferroui_controls::Button::new().upcast();
        let point = |x: f64, pressure: f32| {
            let mut point = ferroui_base::input::raw::RawPointerPoint::new();
            (point.position, point.pressure) = (Point::new(x, 1.0), pressure);
            point
        };
        let before: ferroui_base::input::IntermediatePoints = Rc::new(std::cell::LazyCell::new(Box::new(move || Some(vec![point(1.0, 0.25), point(2.0, 0.75)]))));
        let pointer: Rc<dyn IPointer> = Pointer::new(Pointer::get_next_free_id(), PointerType::Pen, true);
        let moved = InputElement::pointer_moved_event();
        let args = PointerEventArgs::new(Some(moved), button.clone().upcast::<FerroObject>(), pointer, None, Point::new(3.0, 1.0), 0, Default::default(), KeyModifiers::empty()).with_previous_points(Some(before));
        let points = |sequence| {
            let mut out = FerroSlice { data: std::ptr::null(), count: 0, item_size: 0, token: 0 };
            // SAFETY: the list can be written; it is read before it goes back.
            unsafe {
                let status = ferro_avalonia_pointer_points(sequence, 0, &mut out);
                let found: Vec<_> = crate::managed_media::slice(out.data as *const FerroPointerPoint, out.count).iter().map(|point| (point.x, point.y, point.properties.pressure)).collect();
                if status == FERRO_OK {
                    ferroui_capi_base::memory::ferro_slice_release(out.token);
                }
                (status, found)
            }
        };
        // SAFETY: nobody else has the event.
        let sequence = unsafe { (*active(&args, events::POINTER_MOVED).get()).sequence };
        assert_eq!(points(sequence), (FERRO_OK, vec![(1.0, 1.0, 0.25), (2.0, 1.0, 0.75), (3.0, 1.0, 0.5)]));
        route_finished(&args, events::POINTER_MOVED);
        assert!(points(sequence).0 != FERRO_OK, "the event is over");
    }

    /// .NET reads what it hears of an event where FerroUI has it. Needs the UI thread.
    pub(crate) fn what_dotnet_hears_of_an_event_is_there_for_both() {
        // SAFETY: the texts have their lengths, and what is there stays there.
        let of = || unsafe { &*ferro_avalonia_event_of(b"InputElement".as_ptr(), 12, b"Holding".as_ptr(), 7) };
        let (event, before) = (of(), heard(events::HOLDING));
        assert_eq!((event.number, event.heard.get()), (events::HOLDING, before));
        ferro_avalonia_listen(events::HOLDING, HEARS_END);
        assert_eq!(event.heard.get(), before | HEARS_END | FOLLOWED);
        assert!(heard(events::HOLDING) == event.heard.get() && std::ptr::eq(event, of()));
    }

    #[test]
    fn events_without_a_bit_of_their_own_share_the_last_one() {
        assert!((0..SHARED_INTEREST).all(|number| interest_bit(number) == 1 << number));
        assert!([events::SIZE_CHANGED, PLAIN_EVENTS, PLAIN_EVENTS + 40].iter().all(|&number| interest_bit(number) == 1 << 31));
    }

    #[test]
    fn an_event_is_found_by_its_arguments_and_its_kind() {
        let args = RoutedEventArgs::new();
        // SAFETY: nobody else has the event.
        let sequence = |kind| unsafe { (*active(&args, kind).get()).sequence };
        let first = sequence(events::KEY_DOWN);
        assert_eq!(sequence(events::KEY_DOWN), first);
        assert_ne!(sequence(events::TAPPED), first);
        route_finished(&args, events::KEY_DOWN);
        ACTIVE.with(|all| assert!(all.borrow().is_empty(), "what is above an event that ended is gone"));
    }
}
