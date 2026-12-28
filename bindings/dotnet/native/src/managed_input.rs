//! The input of the elements of .NET: the events FerroUI routes are told to the .NET objects on their
//! route, and the events .NET raises are routed by FerroUI. There is one route and one set of arguments;
//! .NET sees them through an [`InputEvent`], made once for an event and the same on all of its route.
//!
//! An object is called for an event in two ways (`managed_events`, generated): where its class overrides
//! the member of the event, in place of the member of the FerroUI class, which `base.` runs; and after the
//! class for its handlers, where it says it has some ([`ferro_avalonia_hears`]).

use crate::managed::{address_of, callbacks, change_interest, interest_of, not_supported, peer_data, status_of};
use crate::managed_calls::ManagedCallbacks;
use crate::managed_collected::let_go;
use crate::managed_events::{self as events, InputEvent};
use crate::managed_media::{give, slice};
use crate::managed_services::data_of_drag;
use crate::managed_text_input as text_input;
use crate::managed_trees::visual_root;
use ferroui_base::input::gesture_recognizers::GestureRecognizer;
use ferroui_base::input::text_input::{TextInputMethodClientRequeryRequestedEventArgs, TextInputMethodClientRequestedEventArgs};
use ferroui_base::input::{
    AccessKeyEventArgs, ContextRequestedEventArgs, DragDropEffects, DragEventArgs, FindNextElementOptions, FocusChangedEventArgs, FocusChangingEventArgs, HoldingRoutedEventArgs, IPointer,
    InputElement, InputMethod, Key, KeyDeviceType, KeyEventArgs, KeyModifiers, KnownPlatformKeyInfoFormats, MouseButton, NavigationMethod, PhysicalKey, PlatformKeyInfo,
    PinchEndedEventArgs, PinchEventArgs, Pointer, PointerCaptureLostEventArgs, PointerDeltaEventArgs, PointerEventArgs, PointerPoint, PointerPressedEventArgs,
    PointerReleasedEventArgs, PointerType, PointerWheelEventArgs, PullDirection, PullGestureEndedEventArgs, PullGestureEventArgs,
    ScrollGestureEndedEventArgs, ScrollGestureEventArgs, ScrollGestureInertiaStartingEventArgs, SwipeGestureEndedEventArgs, SwipeGestureEventArgs, TappedEventArgs,
    TextInputEventArgs, VectorEventArgs, XYFocusNavigationStrategy,
};
use ferroui_base::interactivity::{CancelRoutedEventArgs, EventRoute, IRoutedEventArgs, Interactive, RoutedEvent, RoutedEventArgs, RoutingStrategies};
use ferroui_base::media::text_formatting::TextLayout;
use ferroui_base::utilities::DateTime;
use ferroui_base::{BoxedValue, FerroObject, FerroPropertyChangedEventArgs, ObjectType, Point, Rect, Ref, Size, StyledElement, Upcast, Vector, Visual};
use ferroui_capi::{known_handle, object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_NULL_POINTER, FERRO_OK, FERRO_TYPE_MISMATCH};
use ferroui_capi_base::{enums, opaque, FerroBaseDateTime, FerroBasePointerPointProperties, FerroBaseRect, FerroSlice};
use ferroui_controls::{DrawerClosingEventArgs, Page, PageSelectionChangedEventArgs, PastingFromClipboardEventArgs, RefreshCompletionDeferral, RefreshRequestedEventArgs, RequestBringIntoViewEventArgs, SizeChangedEventArgs, SpinDirection, SpinEventArgs, TextChangedEventArgs, TextChangingEventArgs, TransitionCompletedEventArgs};
use std::cell::{Cell, RefCell, UnsafeCell};
use std::ffi::{c_char, c_void};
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
    /// The changes of properties members of .NET are being told, the innermost last ([`Told`]).
    static CHANGES: RefCell<Vec<*const FerroPropertyChangedEventArgs<'static>>> = const { RefCell::new(Vec::new()) };
    /// The pointers .NET was told or made, the last one of a number last.
    static POINTERS: RefCell<Vec<KnownPointer>> = const { RefCell::new(Vec::new()) };
    /// The texts of the event .NET raises, by their places ([`ferro_avalonia_event_text`]).
    static TEXTS: RefCell<[Vec<u8>; 4]> = const { RefCell::new([const { Vec::new() }; 4]) };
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

/// Where an element is, for .NET: one without an object there gets it when somebody asks for the element.
fn place_of_object(object: &FerroObject) -> *mut c_void {
    std::ptr::from_ref(object).cast_mut().cast()
}

fn place_of_element(element: Option<&Ref<InputElement>>) -> *mut c_void {
    element.map_or(std::ptr::null_mut(), |element| place_of_object((**element).upcast()))
}

// ---- the arguments ------------------------------------------------------------------------------

/// An event without anything in it.
pub(crate) fn empty_event() -> InputEvent {
    // SAFETY: the event is numbers and pointers, for which zero is a value.
    unsafe { std::mem::zeroed() }
}

/// An event of a kind, without anything else in it, for .NET.
pub(crate) fn event_of_kind(kind: i32) -> InputEvent {
    InputEvent { kind, routed_event: object_of_kind(kind), ..empty_event() }
}

/// The object .NET has for an event, null before it asked for it.
fn object_of_kind(kind: i32) -> *mut c_void {
    shared(kind).map_or(std::ptr::null_mut(), |event| event.object.get())
}

/// The weak handle of an object of .NET that is no element: another object gets it when nobody here has it any more, and the object is gone.
pub(crate) struct WeakObject(pub(crate) *mut c_void);

impl Drop for WeakObject {
    fn drop(&mut self) {
        let_go(self.0);
    }
}

/// A pointer .NET knows by its number, with the object it has there, none before a handler asked for it.
struct KnownPointer {
    id: i32,
    pointer: Weak<dyn IPointer>,
    object: Option<Rc<WeakObject>>,
}

/// Writes the pointer of an event: its number, and the object .NET has for it.
pub(crate) fn remember_pointer(event: &mut InputEvent, pointer: &Rc<dyn IPointer>) {
    event.pointer = pointer.id();
    event.pointer_object = POINTERS.with(|pointers| {
        let mut pointers = pointers.borrow_mut();
        let known = pointers.iter().position(|known| std::ptr::addr_eq(known.pointer.as_ptr(), Rc::as_ptr(pointer)));
        // Pointers of an application may share a number: the last one is meant by it.
        let known = known.map_or_else(|| KnownPointer { id: event.pointer, pointer: Rc::downgrade(pointer), object: None }, |at| pointers.remove(at));
        let object = known.object.as_ref().map_or(std::ptr::null_mut(), |object| object.0);
        pointers.retain(|known| known.pointer.strong_count() != 0);
        pointers.push(known);
        object
    });
}

/// Has a number stand for a pointer of an application, whatever had it before.
pub(crate) fn name_pointer(pointer: &Rc<dyn IPointer>, object: Rc<WeakObject>) {
    POINTERS.with(|pointers| pointers.borrow_mut().push(KnownPointer { id: pointer.id(), pointer: Rc::downgrade(pointer), object: Some(object) }));
}

fn pointer_with(id: i32) -> Option<Rc<dyn IPointer>> {
    POINTERS.with(|pointers| pointers.borrow().iter().rev().filter(|known| known.id == id).find_map(|known| known.pointer.upgrade()))
}

pub(crate) fn read_pointer(event: &mut InputEvent, pointer: &Rc<dyn IPointer>) {
    remember_pointer(event, pointer);
    event.pointer_type = pointer.type_() as i32;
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

/// A text where it lies, in arguments that live through the route; null for none.
fn place_of(text: Option<&str>) -> (*const u8, i64) {
    text.map_or((std::ptr::null(), 0), |text| (text.as_ptr(), text.len() as i64))
}

fn read_key(event: &mut InputEvent, key: &KeyEventArgs) {
    event.key = key.key as i32;
    event.physical_key = key.physical_key as i32;
    event.device = key.key_device_type as i32;
    event.modifiers = key.key_modifiers.bits();
    event.consumed = key.consumed_modifiers.map_or(-1, |modifiers| modifiers.bits());
    (event.text, event.text_length) = place_of(key.key_symbol.as_deref());
    (event.key_text, event.key_text_length) = place_of(key.key_text.as_deref());
    (event.alternate_text, event.alternate_text_length) = place_of(key.alternate_key_text.as_deref());
    if let Some(platform) = key.platform_key_info {
        let (scan_code, virtual_key, modifiers) = (platform.scan_code, platform.virtual_key, platform.modifiers);
        event.reported = 1 | i32::from(scan_code.is_some()) << 1 | i32::from(virtual_key.is_some()) << 2 | i32::from(modifiers.is_some()) << 3;
        (event.platform, event.platform_length) = place_of(Some(platform.format));
        (event.scan_code, event.virtual_key, event.platform_modifiers) = (scan_code.unwrap_or(0), virtual_key.unwrap_or(0), modifiers.unwrap_or(0));
    }
}

/// What the arguments of an event carry.
fn read(args: &dyn IRoutedEventArgs, kind: i32, sequence: i64) -> InputEvent {
    let mut event = InputEvent { sequence, ..event_of_kind(kind) };
    if let Some(source) = args.as_routed_event_args().source() {
        event.source = place_of_object(&source);
        let root = source.downcast_ref::<Visual>().and_then(visual_root);
        event.root = root.as_ref().map_or(std::ptr::null_mut(), |root| place_of_object((**root).upcast()));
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
        read_key(&mut event, key);
    } else if let Some(input) = args.downcast_ref::<TextInputEventArgs>() {
        (event.text, event.text_length) = place_of(input.text.as_deref());
    } else if let Some(tapped) = args.downcast_ref::<TappedEventArgs>() {
        read_pointer(&mut event, tapped.pointer());
        let position = tapped.get_position(root.map(|root| &**root));
        (event.x, event.y) = (position.x, position.y);
        event.modifiers = tapped.key_modifiers().bits();
        event.timestamp = tapped.timestamp();
    } else if let Some(focus) = args.downcast_ref::<FocusChangedEventArgs>() {
        event.old_focus = place_of_element(focus.old_focused_element.as_ref());
        event.new_focus = place_of_element(focus.new_focused_element.as_ref());
        event.count = focus.navigation_method as i32;
        event.modifiers = focus.key_modifiers.bits();
    } else if let Some(focus) = args.downcast_ref::<FocusChangingEventArgs>() {
        event.old_focus = place_of_element(focus.old_focused_element.as_ref());
        event.new_focus = place_of_element(focus.new_focused_element().as_ref());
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
        event.new_focus = request.target_object.as_ref().map_or(std::ptr::null_mut(), |target| place_of_object((**target).upcast()));
    } else if let Some(spin) = args.downcast_ref::<SpinEventArgs>() {
        event.count = i32::from(spin.direction() == SpinDirection::Decrease);
        event.button = i32::from(spin.using_mouse_wheel());
    } else if let Some(sized) = args.downcast_ref::<SizeChangedEventArgs>() {
        let (before, now) = (sized.previous_size(), sized.new_size());
        (event.x, event.y, event.delta_x, event.delta_y) = (before.width, before.height, now.width, now.height);
    } else if let Some(selected) = args.downcast_ref::<PageSelectionChangedEventArgs>() {
        let place = |page: Option<Ref<Page>>| page.map_or(std::ptr::null_mut(), |page| place_of_object((*page).upcast()));
        (event.old_focus, event.new_focus) = (place(selected.previous_page()), place(selected.current_page()));
    } else if let Some(shown) = args.downcast_ref::<TransitionCompletedEventArgs>() {
        event.count = i32::from(shown.has_run_to_completion());
        event.contents = crate::managed_content::contents_of([shown.from(), shown.to()]);
    } else if let Some(request) = args.downcast_ref::<RefreshRequestedEventArgs>() {
        // The arguments .NET makes own the handle.
        event.transfer = opaque::insert_rc(request.deferral().clone()) as i64;
    } else if let Some(pasting) = args.downcast_ref::<PastingFromClipboardEventArgs>() {
        event.count = crate::managed_clipboard::pasted_from(pasting);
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

/// The event `args` is, read when .NET is first told of it. .NET hears then where its arguments of the event below are, and puts away what is above them: what
/// ended without an end, as one whose element was gone.
fn active(args: &dyn IRoutedEventArgs, kind: i32) -> Rc<UnsafeCell<InputEvent>> {
    let address = address_of_args(args);
    let known = ACTIVE.with(|all| all.borrow().iter().rev().find(|active| active.is(address, kind)).map(|active| active.event.clone()));
    known.unwrap_or_else(|| {
        // SAFETY: only the number is read, of an event that is in the list.
        let below = ACTIVE.with(|all| all.borrow().iter().rev().map(|active| unsafe { (*active.event.get()).place }).find(|&place| place > 0));
        activate(args, InputEvent { place: -below.unwrap_or(0), ..read(args, kind, next_sequence()) })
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

/// Runs `body` with the arguments of the innermost event of their type that is being handled, where one is.
pub(crate) fn with_active<A: IRoutedEventArgs, T>(body: impl FnOnce(&A) -> T) -> Option<T> {
    let args = ACTIVE.with(|all| all.borrow().iter().rev().map(|active| active.args).find(|args| {
        // SAFETY: the arguments of an event in the list live (`activate`).
        unsafe { &**args }.downcast_ref::<A>().is_some()
    }))?;
    // SAFETY: as above.
    unsafe { &*args }.downcast_ref::<A>().map(body)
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

/// The number of the event of arguments, by which .NET knows it. A plain event .NET did not ask for yet has one from now on.
fn number_of_args(args: &dyn IRoutedEventArgs) -> Option<i32> {
    let event = args.as_routed_event_args().routed_event()?;
    let known = (0..PLAIN_EVENTS).map_while(|number| Some((number, event_of(number)?))).find(|(_, known)| *known == event);
    Some(known.map_or_else(|| number_of_plain(event), |(number, _)| number))
}

/// The number of a plain event.
fn number_of_plain(event: RoutedEvent) -> i32 {
    PLAIN.with(|plain| {
        let mut plain = plain.borrow_mut();
        let at = plain.iter().position(|known| *known == event).unwrap_or_else(|| {
            plain.push(event);
            plain.len() - 1
        });
        PLAIN_EVENTS + at as i32
    })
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
    let before = i32::from(args.as_routed_event_args().handled()) | i32::from(canceled(args) == Some(true)) << 1;
    take(args, event, before);
    let result = body(args);
    write(args, event);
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
/// The way down is finished, and the event goes up again.
const TURNS: i32 = 5;
/// The route is at a handler an application added to it ([`run_added`]).
const ADDED: i32 = 6;
/// What .NET raises has arguments of another class than those of the event.
const OTHER_ARGS: i32 = -1;

fn call(data: *mut c_void, calls: &ManagedCallbacks, args: &dyn IRoutedEventArgs, kind: i32, phase: i32) {
    // SAFETY: .NET gave the function and the data; the event lives through the call.
    tell(args, kind, phase, |event| unsafe {
        // An exception ends the route for .NET. The controls of FerroUI finish theirs.
        if (*event).threw == 0 || (FINISHED..ADDED).contains(&phase) {
            (*event).threw |= i32::from((calls.input)(data, event) < 0);
        }
    });
}

/// The route is at a handler an application added to it, by the handles of the delegate and of what calls it, which .NET gave.
pub(crate) fn run_added(target: &Interactive, args: &dyn IRoutedEventArgs, handler: *mut c_void, adapter: *mut c_void) {
    let (Some(kind), Some(calls)) = (number_of_args(args), callbacks()) else { return };
    let data = data_of(target.upcast());
    if data.is_null() {
        return;
    }
    let event = active(args, kind);
    // SAFETY: nobody has the event now (`call`).
    unsafe { ((*event.get()).handler, (*event.get()).adapter) = (handler, adapter) };
    call(data, &calls, args, kind, ADDED);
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
    } else if let Some(asked) = args.downcast_ref::<TextInputMethodClientRequestedEventArgs>() {
        text_input::write(asked, &mut event.client);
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
    } else if let Some(asked) = args.downcast_ref::<TextInputMethodClientRequestedEventArgs>() {
        text_input::take(asked, &mut event.client);
    } else if let Some(focus) = args.downcast_ref::<FocusChangingEventArgs>().filter(|_| event.handled & 4 != 0) {
        // What a handler of .NET says is the handle of the element the focus goes to.
        let element = object_of(event.new_focus as FerroHandle).and_then(|object| object.cast::<InputElement>());
        if element != focus.new_focused_element() {
            focus.try_set_new_focused_element(element.as_ref());
        }
        event.new_focus = place_of_element(focus.new_focused_element().as_ref());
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
        if heard(kind) & HEARS_END != 0 {
            tell_source(args, kind, TURNS);
        }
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
    tell_source(args, kind, FINISHED);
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

/// Tells .NET at the source of an event that a part of its route is over.
fn tell_source(args: &dyn IRoutedEventArgs, kind: i32, phase: i32) {
    if let Some((calls, source)) = callbacks().zip(args.as_routed_event_args().source()) {
        let source = data_of(&source);
        if !source.is_null() {
            call(source, &calls, args, kind, phase);
        }
    }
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
    if args.as_routed_event_args().route().is_empty() {
        // FerroUI calls the member without a route, whose end would be told.
        deliver(data, &calls, args, kind);
        return true;
    }
    if heard(kind) & FOLLOWED == 0 {
        hear(kind, 0);
    }
    call(data, &calls, args, kind, ON_ROUTE);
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

/// An event for both sides, as long as the thread: one of FerroUI's, or one made for an event of an application. Before .NET raises the event it looks whether anybody listens, on either side.
#[repr(C)]
pub struct FerroRoutedEvent {
    /// How many handlers of its own FerroUI has for the event.
    pub listeners: *const u32,
    /// The number of the event.
    pub number: i32,
    /// What .NET hears of the event (`how` of `ferro_avalonia_listen`); 0: FerroUI does not call .NET for it.
    pub heard: Cell<u32>,
    /// The object of the event in .NET, by a handle .NET writes, null before it asked for the event.
    pub object: Cell<*mut c_void>,
}

/// What both sides know of an event.
fn shared(number: i32) -> Option<&'static FerroRoutedEvent> {
    let at = usize::try_from(number).ok()?;
    if let Some(known) = EVENTS.with(|all| all.borrow().get(at).copied().flatten()) {
        return Some(known);
    }
    let listeners = event_of(number)?.listeners().as_ptr().cast_const();
    let event: &'static FerroRoutedEvent = Box::leak(Box::new(FerroRoutedEvent { listeners, number, heard: Cell::new(0), object: Cell::new(std::ptr::null_mut()) }));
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
pub(crate) fn event_of(number: i32) -> Option<RoutedEvent> {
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
    // `InputMethod` is no class of objects: nobody else registers its event.
    let of_input_method = || matches!((owner, name), ("InputMethod", "TextInputMethodClientRequeryRequested")).then(|| InputMethod::text_input_method_client_requery_requested_event().as_routed_event());
    crate::class_parts::event(owner, name).or_else(of_input_method).or_else(|| ferroui_capi::routed_event_of(owner, name)).map(number_of_plain)
}

/// The event `name` of the class `owner`. Where FerroUI has no such event, or without an owner, it is one made for .NET, with the `strategies` it has there: FerroUI
/// routes the events of an application as its own. Null for a name that is no text. UI thread only.
///
/// # Safety
/// `owner` and `name` have the UTF-8 bytes their lengths say.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_event_of(owner: *const u8, owner_length: i64, name: *const u8, name_length: i64, strategies: i32) -> *const FerroRoutedEvent {
    // SAFETY: the caller's.
    let (owner, name) = unsafe { (std::str::from_utf8(slice(owner, owner_length)), std::str::from_utf8(slice(name, name_length))) };
    let (Ok(owner), Ok(name)) = (owner, name) else {
        return std::ptr::null();
    };
    let known = if owner.is_empty() { None } else { events::number_of(owner, name).or_else(|| plain_number(owner, name)) };
    let made = || number_of_plain(RoutedEvent::new_untyped::<RoutedEventArgs>(name, RoutingStrategies::from_bits_truncate(strategies), Interactive::TYPE));
    shared(known.unwrap_or_else(made)).map_or(std::ptr::null(), std::ptr::from_ref)
}

/// Whether a handler of either side may hear an event that is raised on an element: an element of .NET hears several events by one bit.
pub(crate) fn is_heard_from(element: &Ref<Interactive>, number: i32) -> bool {
    let Some(event) = event_of(number) else { return false };
    if event.listeners().get() != 0 || heard(number) & HEARS_CLASS != 0 {
        return true;
    }
    let is_direct = event.routing_strategies() == RoutingStrategies::DIRECT;
    let mut next = Some(element.clone());
    while let Some(element) = next {
        if interest_of((*element).upcast()) & interest_bit(number) != 0 {
            return true;
        }
        next = if is_direct { None } else { element.interactive_parent() };
    }
    false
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

/// What the FerroUI class of an element answers for a member (`ferro_avalonia_member_<class>_<member>`), false for an element without it.
pub(crate) fn ask_member(element: FerroHandle, member: fn(&FerroObject) -> bool) -> bool {
    let mut answer = false;
    if let Some(object) = object_of(element) {
        status_of(|| answer = member(&object));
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

/// A value a member takes or answers with, in the room of numbers its call has (`given` and `answers` in `members`): at the start of a number, in
/// the form .NET has it in, except that a value there may be none of has a number before it that says whether there is one.
pub(crate) trait Laid: Sized {
    /// How many numbers it has.
    const NUMBERS: usize;
    fn lay(self, room: &mut [f64]);
    /// The value that lies there; `None` where .NET gave none, as an object of an application that failed.
    fn taken(room: &[f64]) -> Option<Self>;
}

impl Laid for f64 {
    const NUMBERS: usize = 1;
    fn lay(self, room: &mut [f64]) {
        room[0] = self;
    }
    fn taken(room: &[f64]) -> Option<Self> {
        Some(room[0])
    }
}

impl Laid for bool {
    const NUMBERS: usize = 1;
    fn lay(self, room: &mut [f64]) {
        room[0] = f64::from_bits(self.into());
    }
    fn taken(room: &[f64]) -> Option<Self> {
        // .NET writes its one byte.
        Some(room[0].to_bits() as u8 != 0)
    }
}

impl Laid for i32 {
    const NUMBERS: usize = 1;
    fn lay(self, room: &mut [f64]) {
        room[0] = f64::from_bits(u64::from(self as u32));
    }
    fn taken(room: &[f64]) -> Option<Self> {
        Some(room[0].to_bits() as i32)
    }
}

impl Laid for ferroui_controls::NavigationType {
    const NUMBERS: usize = 1;
    fn lay(self, room: &mut [f64]) {
        (self as i32).lay(room);
    }
    /// A number that is none of them is what a page is updated with by those who do not say it.
    fn taken(room: &[f64]) -> Option<Self> {
        i32::taken(room).map(|number| ferroui_capi_controls::enums::navigation_type_from(number).unwrap_or(ferroui_controls::NavigationType::Replace))
    }
}

impl Laid for ferroui_base::Point {
    const NUMBERS: usize = 2;
    fn lay(self, room: &mut [f64]) {
        (room[0], room[1]) = (self.x, self.y);
    }
    fn taken(room: &[f64]) -> Option<Self> {
        Some(ferroui_base::Point::new(room[0], room[1]))
    }
}

impl Laid for ferroui_base::PixelPoint {
    const NUMBERS: usize = 1;
    /// Its two numbers lie as the struct has them.
    fn lay(self, room: &mut [f64]) {
        let ([a, b, c, d], [e, f, g, h]) = (self.x.to_ne_bytes(), self.y.to_ne_bytes());
        room[0] = f64::from_ne_bytes([a, b, c, d, e, f, g, h]);
    }
    fn taken(room: &[f64]) -> Option<Self> {
        let [a, b, c, d, e, f, g, h] = room[0].to_ne_bytes();
        Some(Self::new(i32::from_ne_bytes([a, b, c, d]), i32::from_ne_bytes([e, f, g, h])))
    }
}

impl Laid for Size {
    const NUMBERS: usize = 2;
    fn lay(self, room: &mut [f64]) {
        (room[0], room[1]) = (self.width, self.height);
    }
    fn taken(room: &[f64]) -> Option<Self> {
        Some(Size::new(room[0], room[1]))
    }
}

impl Laid for ferroui_base::Rect {
    const NUMBERS: usize = 4;
    fn lay(self, room: &mut [f64]) {
        room[..4].copy_from_slice(&[self.x, self.y, self.width, self.height]);
    }
    fn taken(room: &[f64]) -> Option<Self> {
        Some(ferroui_base::Rect::new(room[0], room[1], room[2], room[3]))
    }
}

impl Laid for ferroui_base::Thickness {
    const NUMBERS: usize = 4;
    fn lay(self, room: &mut [f64]) {
        room[..4].copy_from_slice(&[self.left, self.top, self.right, self.bottom]);
    }
    fn taken(room: &[f64]) -> Option<Self> {
        Some(ferroui_base::Thickness::new(room[0], room[1], room[2], room[3]))
    }
}

impl Laid for ferroui_base::media::Color {
    const NUMBERS: usize = 1;
    /// Its four bytes lie as the struct has them, at the start of the number.
    fn lay(self, room: &mut [f64]) {
        room[0] = f64::from_ne_bytes([self.a, self.r, self.g, self.b, 0, 0, 0, 0]);
    }
    fn taken(room: &[f64]) -> Option<Self> {
        let [a, r, g, b, ..] = room[0].to_ne_bytes();
        Some(Self { a, r, g, b })
    }
}

impl Laid for ferroui_controls::ValidSpinDirections {
    const NUMBERS: usize = 1;
    fn lay(self, room: &mut [f64]) {
        self.bits().lay(room);
    }
    fn taken(room: &[f64]) -> Option<Self> {
        i32::taken(room).map(Self::from_bits_truncate)
    }
}

impl Laid for ferroui_base::input::NavigationDirection {
    const NUMBERS: usize = 1;
    fn lay(self, room: &mut [f64]) {
        enums::navigation_direction_to(self).lay(room);
    }
    fn taken(room: &[f64]) -> Option<Self> {
        i32::taken(room).and_then(|number| enums::navigation_direction_from(number).ok())
    }
}

/// An element: .NET gets its address, which finds the object there, and gives the handle of the object.
impl<T: ObjectType + Upcast<FerroObject>> Laid for Ref<T> {
    const NUMBERS: usize = 1;
    fn lay(self, room: &mut [f64]) {
        room[0] = f64::from_bits(address_of((*self).upcast()) as u64);
    }
    fn taken(room: &[f64]) -> Option<Self> {
        object_of(room[0].to_bits())?.cast()
    }
}

/// A layout of a text: who gets it owns the handle.
impl Laid for Rc<TextLayout> {
    const NUMBERS: usize = 1;
    fn lay(self, room: &mut [f64]) {
        room[0] = f64::from_bits(opaque::insert_rc::<TextLayout>(self));
    }
    fn taken(room: &[f64]) -> Option<Self> {
        opaque::get_rc::<TextLayout>(room[0].to_bits()).ok()
    }
}

/// A text, as UTF-8: where it is, and how many bytes it has. One for .NET is kept until two others came, which is as many as a call has; .NET reads it
/// before anything else runs.
impl Laid for String {
    const NUMBERS: usize = 2;
    fn lay(self, room: &mut [f64]) {
        let (text, length) = crate::managed_automation::keep(self);
        (room[0], room[1]) = (f64::from_bits(text as u64), f64::from_bits(length as u64));
    }
    fn taken(room: &[f64]) -> Option<Self> {
        // SAFETY: .NET keeps the text it gives as long as the call runs (`PeerText`).
        unsafe { text_at(room[0].to_bits() as *const u8, room[1].to_bits() as i64) }
    }
}

impl Laid for ferroui_base::utilities::Decimal {
    const NUMBERS: usize = 2;
    fn lay(self, room: &mut [f64]) {
        let (first, second) = crate::slots::ManagedDecimal::of(&self).halves();
        (room[0], room[1]) = (f64::from_bits(first as u64), f64::from_bits(second as u64));
    }
    fn taken(room: &[f64]) -> Option<Self> {
        Some(crate::slots::ManagedDecimal::of_halves(room[0].to_bits() as i64, room[1].to_bits() as i64).value())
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
    fn taken(room: &[f64]) -> Option<Self> {
        if room[0] == 0.0 { Some(None) } else { T::taken(&room[1..]).map(Some) }
    }
}

impl Laid for () {
    const NUMBERS: usize = 0;
    fn lay(self, _room: &mut [f64]) {}
    fn taken(_room: &[f64]) -> Option<Self> {
        Some(())
    }
}

/// Several values lie one behind the other.
macro_rules! laid_together {
    ($(($($value:ident)+))+) => {$(
        impl<$($value: Laid),+> Laid for ($($value,)+) {
            const NUMBERS: usize = 0 $(+ $value::NUMBERS)+;
            #[allow(non_snake_case)]
            fn lay(self, room: &mut [f64]) {
                let ($($value,)+) = self;
                $(
                    let (own, room) = room.split_at_mut($value::NUMBERS);
                    $value.lay(own);
                )+
                let _ = room;
            }
            #[allow(non_snake_case)]
            fn taken(room: &[f64]) -> Option<Self> {
                $(
                    let (own, room) = room.split_at($value::NUMBERS);
                    let $value = $value::taken(own)?;
                )+
                let _ = room;
                Some(($($value,)+))
            }
        }
    )+};
}

laid_together! { (A) (A B) (A B C) (A B C D) (A B C D E) }

/// The numbers the room of a call has: those of the place of a popup, which is the largest.
pub(crate) const ROOM: usize = 13;

/// As [`asked_member`], for a member that takes values or answers with one that is no `bool` (`given` and `answers` in `members`). `None`: there is no object, or
/// it gave no answer.
pub(crate) fn asked_with<G: Laid, A: Laid>(object: &FerroObject, member: i32, given: G) -> Option<A> {
    const { assert!(G::NUMBERS <= ROOM && A::NUMBERS <= ROOM) };
    let (data, calls) = peer_data(object).zip(callbacks())?;
    let mut room = [0f64; ROOM];
    given.lay(&mut room);
    // SAFETY: .NET gave the function and the data, and reads and writes no more than the room.
    let status = unsafe { (calls.member_with)(data, member, room.as_mut_ptr()) };
    // One that failed left what it was given; .NET throws it again where it called FerroUI. An object of .NET that only the answer names may be collected from
    // here on, so it is taken first.
    let answer = if status < 0 { None } else { A::taken(&room) };
    // What the member changed at other objects, before FerroUI goes on with its answer.
    crate::changes::take();
    answer
}

/// Has the FerroUI class of an element do a member that takes values or answers with one, for .NET: what `asked_with` asks, the other way.
///
/// # Safety
/// `room` has the numbers of a call ([`ROOM`]), with what the member takes.
pub(crate) unsafe fn answer_with<G: Laid, A: Laid>(room: *mut c_void, call: impl FnOnce(G) -> A) {
    const { assert!(G::NUMBERS <= ROOM && A::NUMBERS <= ROOM) };
    // SAFETY: the caller's; .NET waits for the answer, so nobody else has the room meanwhile. It lies on its stack, where a number is.
    let mut numbers = unsafe { room.cast::<[f64; ROOM]>().read_unaligned() };
    let Some(given) = G::taken(&numbers) else { return };
    call(given).lay(&mut numbers);
    // SAFETY: as above.
    unsafe { room.cast::<[f64; ROOM]>().write_unaligned(numbers) };
}

/// The change of a property a member of .NET is told, for `base.` of it, which gets it back ([`again`]) while the member runs.
pub(crate) struct Told;

impl Told {
    pub(crate) fn of(change: &FerroPropertyChangedEventArgs<'_>) -> Self {
        // SAFETY: only the lifetime is changed: the change leaves the list with this value, which the slot that has it drops before it returns.
        let change = unsafe { std::mem::transmute::<*const FerroPropertyChangedEventArgs<'_>, *const FerroPropertyChangedEventArgs<'static>>(change) };
        CHANGES.with(|changes| changes.borrow_mut().push(change));
        Self
    }
}

impl Drop for Told {
    fn drop(&mut self) {
        CHANGES.with(|changes| changes.borrow_mut().pop());
    }
}

/// Gives `body` the change the innermost member of .NET is being told. There is none where an application calls such a member itself.
pub(crate) fn again(body: impl FnOnce(&FerroPropertyChangedEventArgs<'_>)) {
    if let Some(change) = CHANGES.with(|changes| changes.borrow().last().copied()) {
        // SAFETY: the changes in the list live (`Told`).
        body(unsafe { &*change });
    }
}

/// Tells .NET an event with values of an object, by its number in `members`.
pub(crate) fn signal_values<T: Copy, const N: usize>(object: &Ref<FerroObject>, member: i32) -> impl Fn([T; N]) + 'static {
    let weak = object.downgrade();
    move |mut values| {
        if let Some(object) = weak.upgrade() {
            overridden_with(&object, member, &mut values);
        }
    }
}

/// Tells .NET an event with two lists of dates of an object, by its number in `members`: where each is and how many it has. They are there for the call.
pub(crate) fn signal_lists(object: &Ref<FerroObject>, member: i32) -> impl Fn([&[Option<BoxedValue>]; 2]) + 'static {
    let tell = signal_values(object, member);
    move |lists| {
        let lists = lists.map(|list| list.iter().flatten().filter_map(|item| item.downcast_ref::<DateTime>()).map(FerroBaseDateTime::from_rust).collect::<Vec<_>>());
        tell([0, 1].map(|at: usize| [lists[at].as_ptr() as usize, lists[at].len()]));
    }
}

/// Runs a member of the FerroUI class of an element (`ferro_avalonia_member_<class>_<member>`), which says whether the element has it.
pub(crate) fn run_member(element: FerroHandle, member: fn(&FerroObject) -> bool) -> FerroStatus {
    ran(element, member)
}

/// [`run_member`] for one that changes a value in its place, or takes and answers with values.
///
/// # Safety
/// `value` is what the member takes.
pub(crate) unsafe fn run_member_with(element: FerroHandle, value: *mut c_void, member: unsafe fn(&FerroObject, *mut c_void) -> bool) -> FerroStatus {
    // SAFETY: the caller's.
    ran(element, |object| unsafe { member(object, value) })
}

fn ran(element: FerroHandle, member: impl FnOnce(&FerroObject) -> bool) -> FerroStatus {
    let Some(object) = object_of(element) else {
        return FERRO_BAD_HANDLE;
    };
    let mut known = false;
    let status = status_of(|| known = member(&object));
    if status == FERRO_OK && !known { not_supported("the element has no such member") } else { status }
}

// ---- events .NET raises -------------------------------------------------------------------------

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

/// The pointer of an event .NET raises: the one with its number, which lives as long as that of .NET.
pub(crate) fn pointer_for(event: &InputEvent) -> Rc<dyn IPointer> {
    pointer_with(event.pointer).unwrap_or_else(|| Pointer::new(event.pointer, PointerType::Mouse, false))
}

/// Gives an event .NET raises one of its texts: a copy, which is there until the next text of the same place, null for none. The places: 0 the text, or the
/// symbol of the key, 1 the text the key types, 2 the one it has without the modifiers, 3 the name of the platform. UI thread only.
///
/// # Safety
/// `event` can be written, and `text` has the bytes its length says.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_event_text(event: *mut InputEvent, place: i32, text: *const c_char, length: i64) {
    // SAFETY: the caller's.
    let Some(event) = (unsafe { event.as_mut() }) else { return };
    let given = if text.is_null() {
        (std::ptr::null(), 0)
    } else {
        // SAFETY: the caller's.
        let bytes = unsafe { slice(text.cast::<u8>(), length) };
        TEXTS.with(|texts| {
            let kept = &mut texts.borrow_mut()[place as usize & 3];
            kept.clear();
            kept.extend_from_slice(bytes);
            (kept.as_ptr(), bytes.len() as i64)
        })
    };
    match place {
        0 => (event.text, event.text_length) = given,
        1 => (event.key_text, event.key_text_length) = given,
        2 => (event.alternate_text, event.alternate_text_length) = given,
        _ => (event.platform, event.platform_length) = given,
    }
}

/// A text of an event of .NET, `None` for none.
///
/// # Safety
/// `at` is null or has `length` bytes.
pub(crate) unsafe fn text_at(at: *const u8, length: i64) -> Option<String> {
    let length = usize::try_from(length).ok().filter(|_| !at.is_null())?;
    // SAFETY: the caller's.
    Some(String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(at, length) }).into_owned())
}

/// What the platform says of the key of an event of .NET.
///
/// # Safety
/// The name of the platform has the bytes its length says.
pub(crate) unsafe fn platform_key_of(event: &InputEvent) -> Option<PlatformKeyInfo> {
    ferroui_base::ferro_thread_local! {
        /// The names FerroUI has no constant for, each once: a platform has one.
        static NAMES: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
    }
    const KNOWN: [&str; 4] = [KnownPlatformKeyInfoFormats::WIN32, KnownPlatformKeyInfoFormats::X11, KnownPlatformKeyInfoFormats::WAYLAND, KnownPlatformKeyInfoFormats::MACOS];
    let has = |bit: i32| event.reported & bit != 0;
    if !has(1) {
        return None;
    }
    // SAFETY: the caller's.
    let name = unsafe { text_at(event.platform, event.platform_length) }.unwrap_or_default();
    let format = KNOWN.into_iter().find(|known| *known == name).unwrap_or_else(|| {
        NAMES.with_borrow_mut(|names| {
            names.iter().copied().find(|known| *known == name).unwrap_or_else(|| {
                let kept: &'static str = Box::leak(name.into_boxed_str());
                names.push(kept);
                kept
            })
        })
    });
    let mut platform = PlatformKeyInfo::new(format);
    platform.scan_code = has(2).then_some(event.scan_code);
    platform.virtual_key = has(4).then_some(event.virtual_key);
    platform.modifiers = has(8).then_some(event.platform_modifiers);
    Some(platform)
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
    if event.phase == OTHER_ARGS {
        return Some(Box::new(RoutedEventArgs::with_event(&known)));
    }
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
        args.key_device_type = enums::key_device_type_from(event.device).unwrap_or(KeyDeviceType::Keyboard);
        args.consumed_modifiers = (event.consumed >= 0).then(|| KeyModifiers::from_bits_truncate(event.consumed));
        // SAFETY: the caller's, for all of them.
        unsafe {
            args.key_symbol = text_at(event.text, event.text_length);
            args.key_text = text_at(event.key_text, event.key_text_length);
            args.alternate_key_text = text_at(event.alternate_text, event.alternate_text_length);
            args.platform_key_info = platform_key_of(event);
        }
        Box::new(args)
    } else if known.event_args_is::<TextInputEventArgs>() {
        let mut args = TextInputEventArgs::new();
        args.set_routed_event(Some(&known));
        // SAFETY: the caller's.
        args.text = unsafe { text_at(event.text, event.text_length) };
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
    } else if known.event_args_is::<PageSelectionChangedEventArgs>() {
        let page = |data: *mut c_void| object_of(data as FerroHandle).and_then(|object| object.cast::<Page>());
        Box::new(PageSelectionChangedEventArgs::new(Some(&known), page(event.old_focus), page(event.new_focus)))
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
    } else if known.event_args_is::<TextInputMethodClientRequestedEventArgs>() {
        let asked = TextInputMethodClientRequestedEventArgs::new();
        asked.set_routed_event(Some(&known));
        Box::new(asked)
    } else if known.event_args_is::<TextInputMethodClientRequeryRequestedEventArgs>() {
        Box::new(TextInputMethodClientRequeryRequestedEventArgs::with_event())
    } else if known.event_args_is::<AccessKeyEventArgs>() {
        // .NET has no arguments of its own for it: the key is that of the element alone.
        Box::new(AccessKeyEventArgs::new("", false))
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

/// Routes an event .NET raises on an element, or on a route an application built from the element that is the `source` of the event, and gives it its `sequence`,
/// a negative one; .NET finds its arguments by its `place`. `root` is an element of the tree its position is one of the root of, 0 for the tree of the element. [`FERRO_NOT_SUPPORTED`](ferroui_capi::FERRO_NOT_SUPPORTED): only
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
    let route = opaque::is_opaque(element).then_some(element);
    let Some(object) = object_of(if route.is_some() { event.source as FerroHandle } else { element }) else {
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
    let routed = activate(&*args, InputEvent { source: place_of_object(&object), old_focus: std::ptr::null_mut(), new_focus: std::ptr::null_mut(), routed_event: object_of_kind(event.kind), ..*event });
    let mut is_known = true;
    let status = ferroui_capi::shim::run(|| {
        match (recognizer, route) {
            (_, Some(route)) => opaque::with::<EventRoute, _>(route, |route| {
                route.raise_event(&target, &*args);
                Ok(())
            })?,
            (Some(recognizer), _) => is_known = crate::managed_gestures::give(recognizer, &*args),
            _ => target.raise_event(&*args),
        }
        Ok(())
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
    (event.handled, event.count, event.contact, event.client) = (last.handled, last.count, last.contact, last.client);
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

/// The pointer with a number FerroUI told, for the object .NET makes for it, which has the weak handle `object` from now on: a handle the caller releases, 0 for a
/// pointer that is gone. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_pointer_of(number: i32, object: isize) -> FerroHandle {
    let known = pointer_with(number).filter(|known| known.as_any().is::<Pointer>());
    POINTERS.with(|pointers| {
        let mut pointers = pointers.borrow_mut();
        let Some(of) = pointers.iter_mut().rev().find(|known| known.id == number && known.pointer.strong_count() != 0) else { return };
        // The object that had the handle may be gone, and this one has it now.
        if of.object.as_ref().is_none_or(|had| had.0 as isize != object) {
            of.object = Some(Rc::new(WeakObject(object as *mut c_void)));
        }
    });
    // SAFETY: the object is a pointer of FerroUI, whose allocation is the same without the interface.
    known.map_or(0, |known| opaque::insert_rc::<Pointer>(unsafe { Rc::from_raw(Rc::into_raw(known).cast::<Pointer>()) }))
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
    fn laid<T: Laid>(value: T) -> (T, [f64; 4]) {
        let mut room = [0f64; ROOM];
        value.lay(&mut room);
        (T::taken(&room).unwrap(), std::array::from_fn(|at| room[at]))
    }

    /// Each value a member takes or answers with is what it was after it lay in the room of its call, each at its place.
    #[test]
    fn a_value_is_the_same_after_its_room() {
        use ferroui_base::utilities::Decimal;
        let number = Decimal::from_parts(12345, 3, true);
        assert_eq!(laid(number).0, number);
        assert_eq!(laid(Some(number)).0, Some(number));
        assert_eq!(laid(None::<Decimal>).0, None);
        let (values, room) = laid((1.5, -2.5));
        assert_eq!((values, &room[..3]), ((1.5, -2.5), &[1.5, -2.5, 0.0][..]));
        assert_eq!(laid((ferroui_base::Point::new(3.0, 4.0),)).1[..3], [3.0, 4.0, 0.0]);
        assert_eq!((laid(true).0, laid(false).0, laid(-7).0), (true, false, -7));
        assert_eq!(laid(ferroui_controls::NavigationType::Pop).0 as i32, ferroui_controls::NavigationType::Pop as i32);
    }

    /// A `bool` .NET wrote is one byte in the number: what stood in the others before does not count.
    #[test]
    fn a_bool_is_one_byte_of_its_number() {
        assert_eq!(bool::taken(&[f64::from_bits(0xFF00)]), Some(false));
        assert_eq!(bool::taken(&[f64::from_bits(0xFF01)]), Some(true));
    }

    /// The arguments made for an event of .NET have the class the event says, for each event FerroUI has a number for: its class handlers
    /// take them. Needs the UI thread: called by `tests::on_the_ui_thread` of the crate.
    pub(crate) fn an_event_gets_the_arguments_of_its_class() {
        let button: Ref<Interactive> = ferroui_controls::Button::new().upcast();
        // Nobody but FerroUI makes the arguments of a holding: their constructor is not public. No class of FerroUI hears a drag, so one raised by
        // .NET is only for handlers of .NET, which get the arguments it made.
        let others = [events::HOLDING, events::DRAG_ENTER, events::DRAG_OVER, events::DRAG_LEAVE, events::DROP];
        let gestures = ["Pinch", "PinchEnded", "PullGesture", "PullGestureEnded", "ScrollGesture", "ScrollGestureEnded", "ScrollGestureInertiaStarting", "SwipeGesture", "SwipeGestureEnded"];
        let named = [("SplitView", "PaneClosing"), ("TextBox", "TextChanged"), ("TextBox", "TextChanging"), ("Expander", "Expanding"), ("Button", "Click"), ("RefreshVisualizer", "RefreshRequested"), ("InputElement", "TextInputMethodClientRequested"), ("InputMethod", "TextInputMethodClientRequeryRequested")];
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

    /// The details of a key are in the record, and what is made of them says the same: nothing reported is not zero. Needs the UI thread.
    pub(crate) fn the_details_of_a_key_cross_whole() {
        let button: Ref<Interactive> = ferroui_controls::Button::new().upcast();
        let mut platform = PlatformKeyInfo::new(KnownPlatformKeyInfoFormats::MACOS);
        (platform.scan_code, platform.modifiers) = (Some(0), Some(1 << 40));
        let mut key = KeyEventArgs::new();
        (key.key, key.key_symbol, key.key_text, key.consumed_modifiers) = (Key::A, Some("a".into()), Some("\0".into()), Some(KeyModifiers::empty()));
        for platform in [Some(platform), Some(PlatformKeyInfo::new("Own")), None] {
            key.platform_key_info = platform;
            let event = read(&key, events::KEY_DOWN, -1);
            // SAFETY: the texts are those of the key, which lives.
            let made = unsafe { args_for(&event, &button, None) }.unwrap();
            let made = made.downcast_ref::<KeyEventArgs>().unwrap();
            assert_eq!((made.key, &made.key_symbol, &made.key_text, &made.alternate_key_text), (key.key, &key.key_symbol, &key.key_text, &None));
            assert_eq!((made.consumed_modifiers, made.platform_key_info), (key.consumed_modifiers, platform));
        }
        key.consumed_modifiers = None;
        assert_eq!(read(&key, events::KEY_DOWN, -1).consumed, -1);
    }

    ferroui_base::ferro_thread_local! {
        /// How many events .NET has, and whether it was told one it had put away.
        static KEPT: Cell<(i32, bool)> = const { Cell::new((0, false)) };
    }

    /// Does with an event what `InputElement.Route` does.
    unsafe extern "C" fn keep(_: *mut c_void, event: *mut InputEvent) -> FerroStatus {
        // SAFETY: the event lives through the call, and nobody else has it.
        let event = unsafe { &mut *event };
        if event.place <= 0 {
            KEPT.set((1 - event.place, KEPT.get().1));
            event.place = KEPT.get().0;
        }
        let is_missing = KEPT.get().1 || event.place > KEPT.get().0;
        KEPT.set((if event.phase >= FINISHED { event.place - 1 } else { KEPT.get().0 }, is_missing));
        FERRO_OK
    }

    /// An event leaves both lists when it ends, and at the next one when .NET is not told of its end: it has no element any more. Needs the UI thread.
    pub(crate) fn an_event_leaves_both_lists() {
        use crate::managed::ferro_avalonia_managed_callbacks as give_callbacks;
        let calls = ManagedCallbacks { input: keep, ..ManagedCallbacks::none() };
        // SAFETY: the table lives through the call.
        assert_eq!(unsafe { give_callbacks(&calls) }, FERRO_OK);
        let count = || (ACTIVE.with(|all| all.borrow().len()), KEPT.get().0);
        let (data, args, next) = (std::ptr::null_mut(), KeyEventArgs::new(), KeyEventArgs::new());
        let calls = callbacks().unwrap();
        // Without a route it is there for the call.
        deliver(data, &calls, &args, events::KEY_DOWN);
        assert_eq!(count(), (0, 0));
        args.as_routed_event_args().set_route(RoutingStrategies::BUBBLE);
        call(data, &calls, &args, events::KEY_DOWN, ON_ROUTE);
        assert_eq!(count(), (1, 1));
        // What is asked of it on its route leaves it where it is, and another event is above it.
        deliver(data, &calls, &args, events::KEY_DOWN);
        deliver(data, &calls, &next, events::KEY_UP);
        assert_eq!(count(), (1, 1));
        // It has no source: nobody in .NET hears that it is over.
        route_finished(&args, events::KEY_DOWN);
        assert_eq!(count(), (0, 1));
        call(data, &calls, &next, events::KEY_UP, ON_ROUTE);
        assert_eq!(count(), (1, 1), "the arguments of the event before are gone");
        route_finished(&next, events::KEY_UP);
        deliver(data, &calls, &args, events::KEY_DOWN);
        assert_eq!(count(), (0, 0));
        assert!(!KEPT.get().1, "an event .NET hears of is there");
        // SAFETY: as above.
        assert_eq!(unsafe { give_callbacks(&ManagedCallbacks::none()) }, FERRO_OK);
    }

    /// .NET reads what it hears of an event where FerroUI has it. Needs the UI thread.
    pub(crate) fn what_dotnet_hears_of_an_event_is_there_for_both() {
        // SAFETY: the texts have their lengths, and what is there stays there.
        let of = || unsafe { &*ferro_avalonia_event_of(b"InputElement".as_ptr(), 12, b"Holding".as_ptr(), 7, RoutingStrategies::BUBBLE.bits()) };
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
