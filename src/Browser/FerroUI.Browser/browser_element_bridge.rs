//! The element bridge of a view: real elements of the page placed over
//! controls for the native features that need one (#1870, part of #1869).
//!
//! Not in the original, whose browser backend has the hidden input element
//! of the view and nothing else. In the browser nearly every native feature
//! needs a real element and often a user gesture: the pickers of the input
//! elements (`showPicker()`), a `<select>`, autofill (which fills only
//! inputs the user can see), the file chooser. The bridge gives a feature
//! such an element and runs its request in the gesture that started it:
//!
//! - a pool of elements in an overlay layer of the view, above the canvas
//!   (`webapp/modules/ferroui/elementBridge.ts`), created on first use;
//! - each held element is placed over its control, in CSS pixels of the
//!   layer: the canvas offset, its border and padding, a transform or
//!   `zoom` of an ancestor and the device pixel ratio are measured in the
//!   page ([`BrowserViewBox`]), the arithmetic is done here and tested;
//! - the elements are transparent and take pointer events only while a
//!   request is armed, so the rest of the time every press is the view's;
//! - a request runs synchronously inside the pointer or key event that the
//!   framework is dispatching ([`UserGestureScope`]), so the transient user
//!   activation of that event is still valid when the page calls
//!   `showPicker()` or `click()`. Without an activation, or in a browser
//!   without the call, the request is *armed*: the element takes the next
//!   press over the control, and the browser runs the element's own action
//!   with the activation of that press;
//! - the events of the element (`input`, `change`, `cancel`, focus leaving,
//!   a press of an armed element) come back to the handler of the request,
//!   posted to the UI thread, and every request ends with exactly one
//!   [`BrowserElementEvent::Completed`];
//! - the accessible name of the element is the name of the automation peer
//!   of the control;
//! - an element is released when its lease is dropped, when its control is
//!   detached from the visual tree and when the view is disposed.
//!
//! Features use it through [`BrowserElementBridge::for_visual`],
//! [`BrowserElementBridge::acquire`] and [`BrowserElement::request`]. Nothing
//! of it exists until a feature asks for the bridge of a view: nothing runs
//! at start-up, and an input event costs two writes of a `Cell`.

use crate::interop::{element_bridge_helper, JsObject};
use ferroui_geometry::{Rect, Size};
use ferroui_platform_core::Subscription;
use ferroui_platform_core::threading::{Dispatcher, DispatcherPriority};
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::{Rc, Weak};

ferroui_platform_core::ferro_thread_local! {
    /// The input event the framework is dispatching, while it does.
    static GESTURE: Cell<Option<UserGesture>> = const { Cell::new(None) };
}

/// Host abstraction for [`BrowserElementBridge::acquire_host`], decoupling the
/// bridge from UI framework `Control` types.
pub trait IBrowserElementHost: 'static {
    /// The rectangle of the element in its visual root (view DIPs) and the size
    /// of that root; `None` while detached from the view.
    fn rect(&self) -> Option<(Rect, Size)>;
    /// Whether the element is effectively visible in the view.
    fn is_effectively_visible(&self) -> bool;
    /// Accessible name (`aria-label`) of the element.
    fn accessible_name(&self) -> String;
    /// Subscribes to layout updates of the element.
    fn on_layout_updated(&self, handler: Rc<dyn Fn()>) -> Subscription;
    /// Subscribes to visual-tree detachment of the element.
    fn on_detached(&self, handler: Rc<dyn Fn()>) -> Subscription;
}

/// An input event of the page that the framework is dispatching.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UserGestureKind {
    PointerDown,
    PointerUp,
    KeyDown,
    KeyUp,
}

/// An input event being dispatched: whether the page has a transient
/// activation during it. The activation belongs to the window, not to the
/// view whose event it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct UserGesture {
    pub activates: bool,
}

impl UserGesture {
    /// The gesture of an event, with the rule of HTML for the events that
    /// give a transient activation ("activation triggering input event",
    /// https://html.spec.whatwg.org/multipage/interaction.html#tracking-user-activation):
    /// `keydown` of any key but Escape, `mousedown` (a `pointerdown` of a
    /// mouse) and `pointerup` of anything but a mouse. A `pointerup` of a
    /// mouse and a `keyup` still have the activation of their down event, so
    /// they count as well. A `pointerdown` of a touch or a pen gives none:
    /// its activation comes with its `pointerup`.
    pub(crate) fn new(kind: UserGestureKind, pointer_type: &str, key: Option<&str>) -> Self {
        let activates = match kind {
            UserGestureKind::PointerDown => pointer_type == "mouse",
            UserGestureKind::PointerUp => true,
            UserGestureKind::KeyDown | UserGestureKind::KeyUp => key != Some("Escape"),
        };
        Self { activates }
    }

    /// The input event being dispatched, if any.
    pub(crate) fn current() -> Option<UserGesture> {
        GESTURE.with(Cell::get)
    }
}

/// Marks the dispatch of an input event of the page for as long as it lives
/// (the call into the framework of one event). When an inner scope ends, the
/// outer one is current again.
pub(crate) struct UserGestureScope {
    previous: Option<UserGesture>,
}

impl UserGestureScope {
    pub(crate) fn enter(gesture: UserGesture) -> Self {
        Self { previous: GESTURE.with(|current| current.replace(Some(gesture))) }
    }
}

impl Drop for UserGestureScope {
    fn drop(&mut self) {
        GESTURE.with(|current| current.set(self.previous));
    }
}

/// The element the bridge places over a control.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BrowserElementKind {
    /// An `<input>` of the given `type` (`date`, `time`, `datetime-local`,
    /// `month`, `week`, `color`, `file`, `text`, `email`, `password`, ...).
    Input(String),
    /// A `<select>`, with the options of [`BrowserElementOptions::select_options`].
    Select,
    /// A `<button type="button">`.
    Button,
}

impl BrowserElementKind {
    fn tag(&self) -> &'static str {
        match self {
            Self::Input(_) => "input",
            Self::Select => "select",
            Self::Button => "button",
        }
    }
}

impl Default for BrowserElementKind {
    fn default() -> Self {
        Self::Input("text".to_string())
    }
}

/// What an element is made of when it is acquired.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BrowserElementOptions {
    /// The element.
    pub kind: BrowserElementKind,
    /// Attributes of the element by name (`autocomplete`, `min`, `max`,
    /// `step`, `accept`, `multiple`, ...). `type`, `style`, `tabindex` and
    /// the ARIA name are the bridge's.
    pub attributes: Vec<(String, String)>,
    /// The value of the element.
    pub value: Option<String>,
    /// The options of a `<select>`: value and label.
    pub select_options: Vec<(String, String)>,
}

/// What a request does with its element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowserElementAction {
    /// Opens the picker of the element (`showPicker()`) in the current
    /// gesture. Armed without an activation or without `showPicker`. Ends
    /// with the first `change` or `cancel`.
    ShowPicker,
    /// Clicks the element (`click()`: the chooser of a file input) in the
    /// current gesture. Armed without an activation. Ends with the first
    /// `change` or `cancel`.
    Click,
    /// Gives the element the keyboard focus (autofill, the text services of
    /// the element). Needs no activation. Ends when the focus leaves it.
    Focus,
    /// Lets the element take the next presses over its control: the browser
    /// runs the element's own action with the activation of the press. Ends
    /// when the request is cancelled, or with a press elsewhere in the view.
    Arm,
    /// Reports the events of the element (the values the browser fills in,
    /// as autofill does) and runs nothing: no focus, no activation, no
    /// presses. Ends only when the request is cancelled or superseded, or
    /// the element is released; a press on the view does not end it.
    Observe,
}

impl BrowserElementAction {
    /// The code of the action for the page (`elementBridge.ts`).
    fn code(self) -> i32 {
        match self {
            Self::ShowPicker => 0,
            Self::Click => 1,
            Self::Focus => 2,
            Self::Arm => 3,
            Self::Observe => 4,
        }
    }

    /// Whether the first `change` ends the request.
    fn is_one_shot(self) -> bool {
        matches!(self, Self::ShowPicker | Self::Click)
    }
}

/// Where a request stands after [`BrowserElement::request`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowserElementRequestState {
    /// The action ran in the current gesture.
    Running,
    /// The element waits for the next press over its control.
    Armed,
}

/// Why a request was not made. The handler of such a request is never called.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowserElementError {
    /// The element cannot do the action (a picker of a button).
    NotSupported,
    /// The page refused the action.
    Rejected,
    /// The element was released: its control was detached or the view disposed.
    Released,
}

/// How a request ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowserElementCompletion {
    /// A picker or a click ended with a `change`.
    Committed,
    /// The element reported `cancel`, or the request was cancelled.
    Cancelled,
    /// The focus left a focused element, or a press elsewhere in the view
    /// ended the request.
    Dismissed,
    /// A newer request on the same element replaced it.
    Superseded,
    /// The element was released.
    Released,
}

/// What the handler of a request is told, on the UI thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BrowserElementEvent {
    /// The value of the element changed (`input`: typing, autofill).
    Input(String),
    /// The value of the element was committed (`change`).
    Changed(String),
    /// The armed element was pressed: the browser now runs its action.
    Pressed,
    /// The request ended; always the last event, sent once.
    Completed(BrowserElementCompletion),
}

/// The box of the canvas of a view, measured in the page against the layer
/// of the bridge (`ElementBridge.measure`, from `viewBoxOf` of
/// `pointerPosition.ts`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BrowserViewBox {
    /// The corner of the canvas's border box less the corner of the layer,
    /// in client pixels.
    pub offset_x: f64,
    pub offset_y: f64,
    /// Client pixels per CSS pixel of the canvas (a transform or `zoom` of
    /// an ancestor).
    pub scale_x: f64,
    pub scale_y: f64,
    /// Border plus padding of the canvas, left and top, in its CSS pixels.
    pub inset_left: f64,
    pub inset_top: f64,
    /// Logical units of the view per CSS pixel of the canvas's content box.
    pub units_x: f64,
    pub units_y: f64,
    /// Device pixels per CSS pixel (`devicePixelRatio`).
    pub device_pixel_ratio: f64,
}

impl BrowserViewBox {
    /// The box from the nine numbers of `ElementBridge.measure`, in the
    /// order of the fields; `None` for anything that cannot place an element.
    pub(crate) fn from_values(values: &[f64]) -> Option<Self> {
        let [offset_x, offset_y, scale_x, scale_y, inset_left, inset_top, units_x, units_y, device_pixel_ratio] =
            *values
        else {
            return None;
        };
        let view_box = Self {
            offset_x,
            offset_y,
            scale_x,
            scale_y,
            inset_left,
            inset_top,
            units_x,
            units_y,
            device_pixel_ratio: if device_pixel_ratio.is_finite() && device_pixel_ratio > 0.0 {
                device_pixel_ratio
            } else {
                1.0
            },
        };
        let positive = [scale_x, scale_y, units_x, units_y].iter().all(|value| value.is_finite() && *value > 0.0);
        let finite = [offset_x, offset_y, inset_left, inset_top].iter().all(|value| value.is_finite());
        (positive && finite).then_some(view_box)
    }

    /// The rectangle of the layer, in its CSS pixels, over `rect` of the view
    /// (logical units) after clipping it to the view of size `view`; `None`
    /// when nothing of it is in the view.
    ///
    /// The inverse of `viewPoint` of `pointerPosition.ts`: a logical unit is
    /// `1 / units` CSS pixels of the content box, which starts `inset` CSS
    /// pixels into the canvas, whose corner is `offset / scale` CSS pixels
    /// from the corner of the layer (the layer and the canvas are children of
    /// the view element, under the same transforms). The edges are moved out
    /// to whole device pixels so that the element covers the control.
    pub(crate) fn place(&self, rect: Rect, view: Size) -> Option<Rect> {
        let clipped = rect.intersect(Rect::from_size(view));
        if !(clipped.width > 0.0 && clipped.height > 0.0) {
            return None;
        }
        let left = self.offset_x / self.scale_x + self.inset_left + clipped.x / self.units_x;
        let top = self.offset_y / self.scale_y + self.inset_top + clipped.y / self.units_y;
        let right = left + clipped.width / self.units_x;
        let bottom = top + clipped.height / self.units_y;
        let (left, right) = snap_out(left, right, self.device_pixel_ratio * self.scale_x);
        let (top, bottom) = snap_out(top, bottom, self.device_pixel_ratio * self.scale_y);
        Some(Rect::new(left, top, right - left, bottom - top))
    }
}

/// `start` and `end` moved out to the nearest multiples of `1 / per_pixel`.
fn snap_out(start: f64, end: f64, per_pixel: f64) -> (f64, f64) {
    // Within this much of a whole device pixel an edge is on it already: the
    // arithmetic above is not exact.
    const EPSILON: f64 = 1e-6;
    if !(per_pixel.is_finite() && per_pixel > 0.0) {
        return (start, end);
    }
    ((start * per_pixel + EPSILON).floor() / per_pixel, (end * per_pixel - EPSILON).ceil() / per_pixel)
}

/// What the page answers to `ElementBridge.run`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RunStatus {
    Ran,
    /// The page has no transient activation (`NotAllowedError`).
    NoActivation,
    /// The browser has no such call for the element.
    NotSupported,
    Failed,
}

impl RunStatus {
    fn from_code(code: i32) -> Self {
        match code {
            0 => Self::Ran,
            1 => Self::NoActivation,
            2 => Self::NotSupported,
            _ => Self::Failed,
        }
    }
}

/// The events of an element the page reports (`ElementBridge` of the page).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DomEventKind {
    Input,
    Change,
    Cancel,
    Blur,
    Pressed,
}

impl DomEventKind {
    pub(crate) fn from_code(code: i32) -> Option<Self> {
        Some(match code {
            0 => Self::Input,
            1 => Self::Change,
            2 => Self::Cancel,
            3 => Self::Blur,
            4 => Self::Pressed,
            _ => return None,
        })
    }
}

/// The calls the bridge makes into the page; replaced by a recorder in the
/// tests. Elements are numbered by the bridge from 1.
pub(crate) trait IElementBridgePage {
    /// Creates element `id`, a hidden and inert `tag`, in the layer of the
    /// view (created first when there is none).
    fn create_element(&self, id: u32, tag: &str);
    /// Sets an attribute of the element, or removes it (`None`).
    fn set_attribute(&self, id: u32, name: &str, value: Option<&str>);
    fn set_value(&self, id: u32, value: &str);
    /// Replaces the options of a `<select>`.
    fn set_select_options(&self, id: u32, options: &[(String, String)]);
    /// The box of the canvas against the layer; `None` before the layer exists.
    fn measure(&self) -> Option<BrowserViewBox>;
    /// Shows the element at `bounds` (CSS pixels of the layer), or hides it.
    fn set_bounds(&self, id: u32, bounds: Option<Rect>);
    /// Lets the element take pointer events and shows it to assistive
    /// technologies (`true`), or neither.
    fn set_active(&self, id: u32, active: bool);
    /// The request (0 for none) and its action code the events of the
    /// element are reported with.
    fn set_request(&self, id: u32, request: u32, action: i32);
    /// Runs an action on the element.
    fn run(&self, id: u32, action: BrowserElementAction) -> RunStatus;
    /// Gives the keyboard focus back to the view when the element has it.
    fn release_focus(&self, id: u32);
    /// `navigator.userActivation.isActive`, when the page has it.
    fn user_activation(&self) -> Option<bool>;
    /// Hides the element and removes everything a feature set on it.
    fn reset(&self, id: u32);
    /// Removes the layer with its elements.
    fn dispose(&self);
}

/// The page of a view: the layer is created with the first element.
struct ElementBridgePage {
    container: JsObject,
    top_level_id: i32,
    layer: OnceCell<JsObject>,
}

impl ElementBridgePage {
    fn layer(&self) -> &JsObject {
        self.layer.get_or_init(|| element_bridge_helper::create_layer(&self.container, self.top_level_id))
    }
}

impl IElementBridgePage for ElementBridgePage {
    fn create_element(&self, id: u32, tag: &str) {
        element_bridge_helper::create_element(self.layer(), id, tag);
    }

    fn set_attribute(&self, id: u32, name: &str, value: Option<&str>) {
        element_bridge_helper::set_attribute(self.layer(), id, name, value);
    }

    fn set_value(&self, id: u32, value: &str) {
        element_bridge_helper::set_value(self.layer(), id, value);
    }

    fn set_select_options(&self, id: u32, options: &[(String, String)]) {
        element_bridge_helper::clear_options(self.layer(), id);
        for (value, label) in options {
            element_bridge_helper::add_option(self.layer(), id, value, label);
        }
    }

    fn measure(&self) -> Option<BrowserViewBox> {
        let layer = self.layer.get()?;
        BrowserViewBox::from_values(&element_bridge_helper::measure(layer))
    }

    fn set_bounds(&self, id: u32, bounds: Option<Rect>) {
        let bounds = bounds.unwrap_or(Rect::new(0.0, 0.0, -1.0, -1.0));
        element_bridge_helper::set_bounds(self.layer(), id, bounds.x, bounds.y, bounds.width, bounds.height);
    }

    fn set_active(&self, id: u32, active: bool) {
        element_bridge_helper::set_active(self.layer(), id, active);
    }

    fn set_request(&self, id: u32, request: u32, action: i32) {
        element_bridge_helper::set_request(self.layer(), id, request, action);
    }

    fn run(&self, id: u32, action: BrowserElementAction) -> RunStatus {
        RunStatus::from_code(element_bridge_helper::run(self.layer(), id, action.code()))
    }

    fn release_focus(&self, id: u32) {
        element_bridge_helper::release_focus(self.layer(), id);
    }

    fn user_activation(&self) -> Option<bool> {
        match element_bridge_helper::user_activation() {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }

    fn reset(&self, id: u32) {
        element_bridge_helper::reset(self.layer(), id);
    }

    fn dispose(&self) {
        if let Some(layer) = self.layer.get() {
            element_bridge_helper::remove_layer(layer);
        }
    }
}

type Handler = Rc<dyn Fn(BrowserElementEvent)>;

struct PendingRequest {
    id: u32,
    action: BrowserElementAction,
    handler: Handler,
}

/// An element of the pool.
struct Slot {
    tag: &'static str,
    /// Counts the leases, so that a lease of an element released and taken
    /// again does not act on the new holder's element.
    generation: u32,
    held: bool,
    host: Option<Rc<dyn IBrowserElementHost>>,
    /// The rectangle of the view the element lies over, and the size of the view, for an element
    /// held without a host ([`BrowserElementBridge::acquire_at`]).
    anchor: Option<(Rect, Size)>,
    request: Option<PendingRequest>,
    subscriptions: Vec<Subscription>,
    /// What the page was last told.
    active: bool,
    bounds: Option<Rect>,
}

/// The element bridge of one view; see the module documentation.
pub struct BrowserElementBridge {
    this: Weak<Self>,
    top_level_id: i32,
    page: Rc<dyn IElementBridgePage>,
    /// Element `id` is `slots[id - 1]`.
    slots: RefCell<Vec<Slot>>,
    last_request: Cell<u32>,
    disposed: Cell<bool>,
}

impl BrowserElementBridge {
    /// The bridge of the view of `container`.
    pub(crate) fn new(container: JsObject, top_level_id: i32) -> Rc<Self> {
        Self::with_page(top_level_id, Rc::new(ElementBridgePage { container, top_level_id, layer: OnceCell::new() }))
    }

    pub(crate) fn with_page(top_level_id: i32, page: Rc<dyn IElementBridgePage>) -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            this: this.clone(),
            top_level_id,
            page,
            slots: RefCell::new(Vec::new()),
            last_request: Cell::new(0),
            disposed: Cell::new(false),
        })
    }

    /// The id of the top-level of the view.
    pub fn top_level_id(&self) -> i32 {
        self.top_level_id
    }

    /// Whether the page has a transient user activation now: what the page
    /// says (`navigator.userActivation`) where it can tell, and otherwise
    /// whether the framework is dispatching a pointer or key event that
    /// gives one. A feature that needs the activation for a call of its
    /// own (`navigator.share`, a clipboard write) asks this and makes the
    /// call before the dispatch of the event ends.
    pub fn has_user_activation(&self) -> bool {
        match self.page.user_activation() {
            Some(active) => active,
            None => UserGesture::current().is_some_and(|gesture| gesture.activates),
        }
    }

    /// Takes an element of the pool, or a new one, makes it after `options`
    /// and places it over `host` for as long as the returned lease lives
    /// and the host stays attached. `None` once the view is disposed.
    pub fn acquire_host(
        &self,
        host: Rc<dyn IBrowserElementHost>,
        options: &BrowserElementOptions,
    ) -> Option<BrowserElement> {
        let (element, id, generation) = self.take_slot(Some(host.clone()), None, options)?;
        self.update_name(id, &*host);

        let weak = self.this.clone();
        let layout = host.on_layout_updated(Rc::new(move || {
            if let Some(bridge) = weak.upgrade() {
                if bridge.is_current(id, generation) {
                    bridge.place(id);
                }
            }
        }));
        let weak = self.this.clone();
        let detached = host.on_detached(Rc::new(move || {
            if let Some(bridge) = weak.upgrade() {
                bridge.release(id, generation);
            }
        }));
        if let Some(slot) = self.slots.borrow_mut().get_mut(Self::slot_index(id)) {
            slot.subscriptions = vec![layout, detached];
        }
        self.place(id);
        Some(element)
    }

    /// Takes an element as [`acquire_host`](Self::acquire_host) does, placed over `rect` of the view
    /// (device-independent pixels of the top level, in a view of size `view`) instead of over a
    /// host: for a feature that knows only where its control is, as a picker of the platform
    /// does (`IPlatformPickerImpl`). The element stays where it is put until
    /// [`BrowserElement::move_to`] and has no accessible name but the `aria-label` of `options`.
    /// `None` once the view is disposed.
    pub fn acquire_at(&self, rect: Rect, view: Size, options: &BrowserElementOptions) -> Option<BrowserElement> {
        let (element, id, _) = self.take_slot(None, Some((rect, view)), options)?;
        self.place(id);
        Some(element)
    }

    /// Takes a slot for a host or an anchor and makes its element after `options`.
    fn take_slot(
        &self,
        host: Option<Rc<dyn IBrowserElementHost>>,
        anchor: Option<(Rect, Size)>,
        options: &BrowserElementOptions,
    ) -> Option<(BrowserElement, u32, u32)> {
        if self.disposed.get() {
            return None;
        }
        let this = self.this.upgrade()?;
        let tag = options.kind.tag();
        let (id, created, generation) = {
            let mut slots = self.slots.borrow_mut();
            let free = slots.iter().position(|slot| !slot.held && slot.tag == tag);
            let (index, created) = match free {
                Some(index) => (index, false),
                None => {
                    slots.push(Slot {
                        tag,
                        generation: 0,
                        held: false,
                        host: None,
                        anchor: None,
                        request: None,
                        subscriptions: Vec::new(),
                        active: false,
                        bounds: None,
                    });
                    (slots.len() - 1, true)
                }
            };
            let slot = &mut slots[index];
            slot.generation = slot.generation.wrapping_add(1);
            slot.held = true;
            slot.host = host;
            slot.anchor = anchor;
            (index as u32 + 1, created, slot.generation)
        };
        if created {
            self.page.create_element(id, tag);
        }
        if let BrowserElementKind::Input(input_type) = &options.kind {
            self.page.set_attribute(id, "type", Some(input_type));
        }
        if matches!(options.kind, BrowserElementKind::Button) {
            self.page.set_attribute(id, "type", Some("button"));
        }
        for (name, value) in &options.attributes {
            self.page.set_attribute(id, name, Some(value));
        }
        if matches!(options.kind, BrowserElementKind::Select) {
            self.page.set_select_options(id, &options.select_options);
        }
        if let Some(value) = &options.value {
            self.page.set_value(id, value);
        }
        Some((BrowserElement { bridge: this, id, generation }, id, generation))
    }

    /// The index of element `id`; out of range for 0, so that a lookup finds nothing.
    fn slot_index(id: u32) -> usize {
        (id as usize).wrapping_sub(1)
    }

    fn is_current(&self, id: u32, generation: u32) -> bool {
        self.slots.borrow().get(Self::slot_index(id)).is_some_and(|slot| slot.held && slot.generation == generation)
    }

    fn update_name(&self, id: u32, host: &dyn IBrowserElementHost) {
        let name = host.accessible_name();
        self.page.set_attribute(id, "aria-label", (!name.is_empty()).then_some(name.as_str()));
    }

    fn host_of(&self, id: u32) -> Option<Rc<dyn IBrowserElementHost>> {
        self.slots.borrow().get(Self::slot_index(id))?.host.clone()
    }

    /// Places element `id` over its host (or its anchor), or hides it
    /// while the host is not in the view.
    fn place(&self, id: u32) {
        let anchor = self.slots.borrow().get(Self::slot_index(id)).and_then(|slot| slot.anchor);
        let target = match anchor {
            Some(anchor) => Some(anchor),
            None => self
                .host_of(id)
                .filter(|host| host.is_effectively_visible())
                .and_then(|host| host.rect()),
        };
        let bounds = target.and_then(|(rect, view)| self.page.measure()?.place(rect, view));
        let changed = {
            let mut slots = self.slots.borrow_mut();
            match slots.get_mut(Self::slot_index(id)) {
                Some(slot) if slot.held && slot.bounds != bounds => {
                    slot.bounds = bounds;
                    true
                }
                _ => false,
            }
        };
        if changed {
            self.page.set_bounds(id, bounds);
        }
    }

    fn set_active(&self, id: u32, active: bool) {
        let changed = {
            let mut slots = self.slots.borrow_mut();
            match slots.get_mut(Self::slot_index(id)) {
                Some(slot) if slot.active != active => {
                    slot.active = active;
                    true
                }
                _ => false,
            }
        };
        if changed {
            self.page.set_active(id, active);
        }
    }

    fn next_request_id(&self) -> u32 {
        let id = self.last_request.get().wrapping_add(1).max(1);
        self.last_request.set(id);
        id
    }

    /// The request of element `id`, when it is `request` (any with `None`).
    fn take_request(&self, id: u32, request: Option<u32>) -> Option<PendingRequest> {
        let mut slots = self.slots.borrow_mut();
        let slot = slots.get_mut(Self::slot_index(id))?;
        if request.is_some_and(|request| slot.request.as_ref().map(|pending| pending.id) != Some(request)) {
            return None;
        }
        slot.request.take()
    }

    /// Detaches a request from its element, returning it.
    fn detach_request(&self, id: u32, request: Option<u32>) -> Option<PendingRequest> {
        let pending = self.take_request(id, request)?;
        self.page.set_request(id, 0, -1);
        self.set_active(id, false);
        if pending.action == BrowserElementAction::Focus {
            self.page.release_focus(id);
        }
        Some(pending)
    }

    /// Ends the request of element `id` (`request`, or any with `None`).
    fn end_request(&self, id: u32, request: Option<u32>, completion: BrowserElementCompletion) {
        if let Some(pending) = self.detach_request(id, request) {
            deliver(&pending.handler, BrowserElementEvent::Completed(completion));
        }
    }

    /// Lets the element of request `request` take the next press.
    fn arm(&self, id: u32, request: u32) -> BrowserElementRequestState {
        let current = self
            .slots
            .borrow()
            .get(Self::slot_index(id))
            .and_then(|slot| slot.request.as_ref())
            .is_some_and(|pending| pending.id == request);
        if current {
            self.set_active(id, true);
            BrowserElementRequestState::Armed
        } else {
            // Ended while the page ran it: its completion is on its way.
            BrowserElementRequestState::Running
        }
    }

    fn request(
        &self,
        id: u32,
        action: BrowserElementAction,
        handler: Handler,
    ) -> Result<BrowserElementRequestState, BrowserElementError> {
        let (tag, host) = {
            let slots = self.slots.borrow();
            let slot = slots.get(Self::slot_index(id)).ok_or(BrowserElementError::Released)?;
            (slot.tag, slot.host.clone())
        };
        if action == BrowserElementAction::ShowPicker && tag == "button" {
            return Err(BrowserElementError::NotSupported);
        }
        // Read before anything runs in the page: the page answers for the event of now.
        let activation = self.has_user_activation();
        self.end_request(id, None, BrowserElementCompletion::Superseded);

        let request = self.next_request_id();
        if let Some(slot) = self.slots.borrow_mut().get_mut(Self::slot_index(id)) {
            slot.request = Some(PendingRequest { id: request, action, handler });
        }
        if let Some(host) = &host {
            self.update_name(id, &**host);
        }
        self.place(id);
        self.page.set_request(id, request, action.code());

        let status = match action {
            BrowserElementAction::Arm => return Ok(self.arm(id, request)),
            BrowserElementAction::Observe => return Ok(BrowserElementRequestState::Running),
            BrowserElementAction::ShowPicker | BrowserElementAction::Click if !activation => {
                return Ok(self.arm(id, request));
            }
            _ => self.page.run(id, action),
        };
        match (status, action) {
            (RunStatus::Ran, _) => Ok(BrowserElementRequestState::Running),
            (
                RunStatus::NoActivation | RunStatus::NotSupported,
                BrowserElementAction::ShowPicker | BrowserElementAction::Click,
            ) => Ok(self.arm(id, request)),
            (RunStatus::NotSupported, _) => {
                drop(self.detach_request(id, Some(request)));
                Err(BrowserElementError::NotSupported)
            }
            _ => {
                drop(self.detach_request(id, Some(request)));
                Err(BrowserElementError::Rejected)
            }
        }
    }

    /// An event of element `id`, reported by the page for request `request`.
    /// Events of a request that has ended are dropped.
    pub(crate) fn on_dom_event(&self, id: u32, request: u32, kind: DomEventKind, value: Option<String>) {
        let (handler, action) = {
            let slots = self.slots.borrow();
            let Some(pending) = slots.get(Self::slot_index(id)).and_then(|slot| slot.request.as_ref()) else {
                return;
            };
            if pending.id != request {
                return;
            }
            (pending.handler.clone(), pending.action)
        };
        let value = value.unwrap_or_default();
        match kind {
            DomEventKind::Input => deliver(&handler, BrowserElementEvent::Input(value)),
            DomEventKind::Change => {
                deliver(&handler, BrowserElementEvent::Changed(value));
                if action.is_one_shot() {
                    self.end_request(id, Some(request), BrowserElementCompletion::Committed);
                }
            }
            DomEventKind::Cancel => self.end_request(id, Some(request), BrowserElementCompletion::Cancelled),
            // A picker keeps its request when the focus moves: on some phones the element loses
            // the focus before it reports the change.
            DomEventKind::Blur if action == BrowserElementAction::Focus => {
                self.end_request(id, Some(request), BrowserElementCompletion::Dismissed);
            }
            DomEventKind::Blur => {}
            DomEventKind::Pressed => deliver(&handler, BrowserElementEvent::Pressed),
        }
    }

    /// A pointer went down on the view itself, not on an element of the
    /// bridge: the requests of the view end, but those that only observe
    /// their element. Called before the framework sees the press, so a
    /// request made for this press stays.
    pub(crate) fn on_view_pointer_down(&self) {
        let pending: Vec<u32> = self
            .slots
            .borrow()
            .iter()
            .enumerate()
            .filter(|(_, slot)| {
                slot.request.as_ref().is_some_and(|pending| pending.action != BrowserElementAction::Observe)
            })
            .map(|(index, _)| index as u32 + 1)
            .collect();
        for id in pending {
            self.end_request(id, None, BrowserElementCompletion::Dismissed);
        }
    }

    fn cancel(&self, id: u32, generation: u32) {
        if self.is_current(id, generation) {
            self.end_request(id, None, BrowserElementCompletion::Cancelled);
        }
    }

    /// Gives element `id` back to the pool, when lease `generation` holds it.
    fn release(&self, id: u32, generation: u32) {
        if !self.is_current(id, generation) {
            return;
        }
        self.end_request(id, None, BrowserElementCompletion::Released);
        let subscriptions = {
            let mut slots = self.slots.borrow_mut();
            let slot = &mut slots[Self::slot_index(id)];
            slot.held = false;
            slot.host = None;
            slot.anchor = None;
            slot.bounds = None;
            slot.active = false;
            std::mem::take(&mut slot.subscriptions)
        };
        drop(subscriptions);
        self.page.reset(id);
    }

    /// Releases every element and removes the layer: the view is disposed.
    pub(crate) fn dispose(&self) {
        if self.disposed.replace(true) {
            return;
        }
        let held: Vec<(u32, u32)> = self
            .slots
            .borrow()
            .iter()
            .enumerate()
            .filter(|(_, slot)| slot.held)
            .map(|(index, slot)| (index as u32 + 1, slot.generation))
            .collect();
        for (id, generation) in held {
            self.release(id, generation);
        }
        self.page.dispose();
    }

    /// How many elements the pool has, held or free.
    pub fn pool_size(&self) -> usize {
        self.slots.borrow().len()
    }
}

/// Calls the handler of a request on the UI thread, after the event of the
/// page that caused it: the handler can do anything, the dispatch of that
/// event included, without the bridge being in the middle of a call.
fn deliver(handler: &Handler, event: BrowserElementEvent) {
    let handler = handler.clone();
    Dispatcher::ui_thread().post_local(move || handler(event), DispatcherPriority::INPUT);
}

/// An element of the bridge held for a host; released when dropped.
pub struct BrowserElement {
    bridge: Rc<BrowserElementBridge>,
    id: u32,
    generation: u32,
}

impl BrowserElement {
    /// The number of the element in its bridge (`data-ferroui-element` in the page).
    pub fn id(&self) -> u32 {
        self.id
    }

    /// Whether the lease still holds its element: `false` once the host
    /// was detached or the view disposed.
    pub fn is_held(&self) -> bool {
        self.bridge.is_current(self.id, self.generation)
    }

    /// Sets the value of the element.
    pub fn set_value(&self, value: &str) {
        if self.is_held() {
            self.bridge.page.set_value(self.id, value);
        }
    }

    /// Sets an attribute of the element, or removes it (`None`).
    pub fn set_attribute(&self, name: &str, value: Option<&str>) {
        if self.is_held() {
            self.bridge.page.set_attribute(self.id, name, value);
        }
    }

    /// Moves an element held without a host ([`BrowserElementBridge::acquire_at`]) over
    /// `rect` of a view of size `view`; nothing for an element over a host.
    pub fn move_to(&self, rect: Rect, view: Size) {
        if !self.is_held() {
            return;
        }
        let moved = match self.bridge.slots.borrow_mut().get_mut(BrowserElementBridge::slot_index(self.id)) {
            Some(slot) if slot.anchor.is_some() => {
                slot.anchor = Some((rect, view));
                true
            }
            _ => false,
        };
        if moved {
            self.bridge.place(self.id);
        }
    }

    /// Places the element over its host again now. The bridge does it
    /// after every layout pass; a render transform that moves the host
    /// without a layout pass needs this.
    pub fn update_placement(&self) {
        if self.is_held() {
            self.bridge.place(self.id);
        }
    }

    /// Runs `action` on the element. Call it while the framework dispatches
    /// the pointer or key event that asked for it (a `Click` handler, a key
    /// handler): the page then still has the transient activation of that
    /// event. A newer request ends the one before with
    /// [`BrowserElementCompletion::Superseded`].
    ///
    /// On success, `handler` is called on the UI thread with the events of
    /// the request, the last one [`BrowserElementEvent::Completed`]. On an
    /// error it is never called.
    pub fn request(
        &self,
        action: BrowserElementAction,
        handler: impl Fn(BrowserElementEvent) + 'static,
    ) -> Result<BrowserElementRequestState, BrowserElementError> {
        if !self.is_held() {
            return Err(BrowserElementError::Released);
        }
        self.bridge.request(self.id, action, Rc::new(handler))
    }

    /// Ends the request of the element, if any, with
    /// [`BrowserElementCompletion::Cancelled`].
    pub fn cancel(&self) {
        self.bridge.cancel(self.id, self.generation);
    }
}

impl Drop for BrowserElement {
    fn drop(&mut self) {
        self.bridge.release(self.id, self.generation);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_box_places_and_clips_control_rects() {
        let view_box = BrowserViewBox::from_values(&[10.0, 20.0, 1.0, 1.0, 2.0, 3.0, 1.0, 1.0, 2.0]).unwrap();
        let placed = view_box.place(Rect::new(5.0, 6.0, 40.0, 20.0), Size::new(200.0, 100.0)).unwrap();
        assert_eq!(Rect::new(17.0, 29.0, 40.0, 20.0), placed);
        assert!(view_box.place(Rect::new(300.0, 0.0, 10.0, 10.0), Size::new(200.0, 100.0)).is_none());
    }

    #[test]
    fn user_gesture_tracks_html_activation_rules() {
        assert!(UserGesture::new(UserGestureKind::PointerDown, "mouse", None).activates);
        assert!(!UserGesture::new(UserGestureKind::PointerDown, "touch", None).activates);
        assert!(UserGesture::new(UserGestureKind::PointerUp, "touch", None).activates);
        assert!(UserGesture::new(UserGestureKind::KeyDown, "", Some("Enter")).activates);
        assert!(!UserGesture::new(UserGestureKind::KeyDown, "", Some("Escape")).activates);
    }
}
