use crate::browser_data_transfer_helper::{IReadableDataItems, JsReadableDataItems};
use crate::browser_drag_data_transfer::BrowserDragDataTransfer;
use crate::browser_input_pane::BrowserInputPane;
use crate::browser_text_input_method::BrowserTextInputMethod;
use crate::interop::{ferro_module, input_helper, JsObject};
use crate::key_interop;
use ferroui_geometry::{Point, Rect, Size, Vector};
use ferroui_platform_core::threading::Dispatcher;
use ferroui_windowing_contracts::input::{
    DragDropEffects, IDataTransfer, InputDeviceId, InputDeviceKind, IntermediatePoints, KeyDeviceType,
    PlatformRawDragEvent, PlatformRawInputEvent, PlatformRawInputEventKind, PlatformRawKeyEvent,
    PlatformRawPointerEvent, PlatformRawTextEvent, PlatformRawTouchEvent, PlatformRawWheelEvent,
    RawDragEventType, RawInputModifiers, RawKeyEventType, RawPointerEventType, RawPointerPoint, WindowId,
};
use std::any::Any;
use std::cell::{Cell, LazyCell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Instant;

/// The pointer capture of the element of a top-level; replaced by a
/// recorder in the tests.
pub trait IPointerCapture: 'static {
    fn set_pointer_capture(&self, pointer_id: i64);
    fn release_pointer_capture(&self, pointer_id: i64);
}

/// The pointer capture of an element of the page.
pub(crate) struct ContainerPointerCapture {
    container: JsObject,
}

impl ContainerPointerCapture {
    pub(crate) fn new(container: JsObject) -> Self {
        Self { container }
    }
}

impl IPointerCapture for ContainerPointerCapture {
    fn set_pointer_capture(&self, pointer_id: i64) {
        input_helper::set_pointer_capture(&self.container, pointer_id);
    }

    fn release_pointer_capture(&self, pointer_id: i64) {
        input_helper::release_pointer_capture(&self.container, pointer_id);
    }
}

/// Optional factory registered by `ferroui-platform-integration` to attach a UI-layer
/// pointer-capture mouse device hint (`Rc<dyn IInputDevice>` inside `Rc<dyn Any>`) to
/// mouse [`PlatformRawInputEvent`]s so FerroUI `Pointer::capture` mirrors onto DOM
/// `setPointerCapture`/`releasePointerCapture`.
pub type BrowserMouseDeviceHintFactory = Rc<dyn Fn(i64, Rc<dyn IPointerCapture>) -> Rc<dyn Any>>;

ferroui_platform_core::ferro_thread_local! {
    static MOUSE_DEVICE_HINT_FACTORY: RefCell<Option<BrowserMouseDeviceHintFactory>> = const { RefCell::new(None) };
}

/// Registers an optional mouse device-hint factory for browser pointer capture integration.
pub fn register_browser_mouse_device_hint_factory(factory: Option<BrowserMouseDeviceHintFactory>) {
    MOUSE_DEVICE_HINT_FACTORY.with(|slot| *slot.borrow_mut() = factory);
}

/// What the input handler needs from the top-level it belongs to; replaced
/// by a recorder in the tests.
pub(crate) trait IInputTopLevel {
    /// Window identifier stamped on emitted [`PlatformRawInputEvent`]s.
    fn window_id(&self) -> WindowId;

    /// Whether the top-level has an input callback attached.
    fn has_input_listener(&self) -> bool;

    /// Calls the input callback of the top-level, if it has one.
    fn dispatch_input(&self, args: Rc<PlatformRawInputEvent>);

    /// The client size of the top-level: what the wheel scrolls by when
    /// the page reports its deltas in pages.
    fn page_size(&self) -> Size;
}

/// The calls the input handler makes into the page; replaced by a recorder
/// in the tests.
pub(crate) trait IInputPage {
    fn subscribe_input_events(&self, top_level_id: i32);
    fn unsubscribe_input_events(&self);
    fn get_coalesced_events(&self, pointer_event: &JsObject) -> Vec<f64>;
}

struct InputPage {
    container: JsObject,
    subscription: RefCell<Option<JsObject>>,
}

impl IInputPage for InputPage {
    fn subscribe_input_events(&self, top_level_id: i32) {
        let subscription = input_helper::subscribe_input_events(&self.container, top_level_id);
        let old = self.subscription.replace(Some(subscription));
        drop(old);
    }

    fn unsubscribe_input_events(&self) {
        let subscription = self.subscription.borrow_mut().take();
        if let Some(subscription) = subscription {
            input_helper::unsubscribe_input_events(&subscription);
        }
    }

    fn get_coalesced_events(&self, pointer_event: &JsObject) -> Vec<f64> {
        input_helper::get_coalesced_events(pointer_event)
    }
}

/// `deltaMode` of a wheel event: the deltas are pixels (the unit of every
/// mode that is not one of the two below).
#[cfg(test)]
const DOM_DELTA_PIXEL: i32 = 0;
/// `deltaMode` of a wheel event: the deltas are lines.
const DOM_DELTA_LINE: i32 = 1;
/// `deltaMode` of a wheel event: the deltas are pages.
const DOM_DELTA_PAGE: i32 = 2;

/// The pixels the wheel delta of the framework stands for: the scroll
/// content presenter scrolls 50 units per delta of 1, and the reference
/// implementation of this backend divides the pixel deltas by 50.
const PIXELS_PER_WHEEL_DELTA: f64 = 50.0;

/// The lines of a wheel event that make one unit of the wheel delta of the
/// framework.
const LINES_PER_WHEEL_DELTA: f64 = 3.0;

/// The numbers the page sends per coalesced point.
const ITEMS_PER_POINT: usize = 6;

/// Turns the events of the element of a top-level into raw input events
/// and delivers them to the top-level.
pub struct BrowserInputHandler {
    weak_self: Weak<BrowserInputHandler>,
    top_level_impl: Weak<dyn IInputTopLevel>,
    page: Box<dyn IInputPage>,
    container: Rc<dyn IPointerCapture>,
    /// Set by `dispose`: late events of the page are dropped.
    disposed: Cell<bool>,
    sw: Instant,
    /// The time stamp of the last pointer event: the time stamps of the
    /// events of the page do not go back.
    last_pointer_timestamp: Cell<u64>,
    /// The touch points the page reported down and not yet up or cancelled (not in the
    /// original), in the order of the events: what `on_touch_sequence_start` retires.
    active_touches: RefCell<Vec<i64>>,
    /// Cached per-pointer-id opaque device hints supplied by `MOUSE_DEVICE_HINT_FACTORY`.
    mouse_device_hints: RefCell<Vec<(i64, Rc<dyn Any>)>>,
    text_input_method: Rc<BrowserTextInputMethod>,
    input_pane: Rc<BrowserInputPane>,
}

impl BrowserInputHandler {
    /// Creates the input handler of a top-level and subscribes to the input
    /// events of `container`.
    ///
    /// # Panics
    /// Panics when `container` is null or undefined.
    pub(crate) fn new(
        top_level_impl: Weak<dyn IInputTopLevel>,
        container: JsObject,
        input_element: JsObject,
        top_level_id: i32,
    ) -> Rc<Self> {
        if container.is_null() || container.is_undefined() {
            panic!("Value cannot be null. (Parameter 'container')");
        }

        let page = InputPage { container: container.clone(), subscription: RefCell::new(None) };
        let capture = Rc::new(ContainerPointerCapture::new(container.clone()));

        Self::create(top_level_impl, Box::new(page), capture, top_level_id, move |this| {
            BrowserTextInputMethod::new(this, container, input_element, top_level_id)
        })
    }

    fn create(
        top_level_impl: Weak<dyn IInputTopLevel>,
        page: Box<dyn IInputPage>,
        container: Rc<dyn IPointerCapture>,
        top_level_id: i32,
        text_input_method: impl FnOnce(Weak<BrowserInputHandler>) -> Rc<BrowserTextInputMethod>,
    ) -> Rc<Self> {
        let this = Rc::new_cyclic(|weak_self: &Weak<BrowserInputHandler>| Self {
            weak_self: weak_self.clone(),
            top_level_impl,
            page,
            container,
            disposed: Cell::new(false),
            sw: Instant::now(),
            last_pointer_timestamp: Cell::new(0),
            active_touches: RefCell::new(Vec::new()),
            mouse_device_hints: RefCell::new(Vec::new()),
            text_input_method: text_input_method(weak_self.clone()),
            input_pane: BrowserInputPane::new(),
        });

        this.page.subscribe_input_events(top_level_id);

        this
    }

    #[cfg(test)]
    fn with_page(
        top_level_impl: Weak<dyn IInputTopLevel>,
        page: Box<dyn IInputPage>,
        container: Rc<dyn IPointerCapture>,
        text_input_page: Box<dyn crate::browser_text_input_method::ITextInputPage>,
        top_level_id: i32,
    ) -> Rc<Self> {
        Self::create(top_level_impl, page, container, top_level_id, move |this| {
            BrowserTextInputMethod::with_page(this, text_input_page)
        })
    }

    /// The text input method of the top-level.
    pub fn text_input_method(&self) -> &Rc<BrowserTextInputMethod> {
        &self.text_input_method
    }

    /// The input pane of the top-level.
    pub fn input_pane(&self) -> &Rc<BrowserInputPane> {
        &self.input_pane
    }

    /// The milliseconds since the handler was created: the time stamp of
    /// the raw input events.
    pub fn timestamp(&self) -> u64 {
        self.sw.elapsed().as_millis() as u64
    }

    fn event_timestamp(&self, event_age: f64) -> u64 {
        let now = self.sw.elapsed().as_secs_f64() * 1000.0;
        let timestamp = Self::pointer_timestamp(now, event_age, self.last_pointer_timestamp.get());
        self.last_pointer_timestamp.set(timestamp);
        timestamp
    }

    fn pointer_timestamp(now: f64, event_age: f64, last: u64) -> u64 {
        let age = if (0.0..=now).contains(&event_age) { event_age } else { 0.0 };
        ((now - age).max(0.0) as u64).max(last)
    }

    /// Ends the subscription to the input events of the element and
    /// retires the text input method: a late event of the page reaches no consumer.
    pub(crate) fn dispose(&self) {
        if self.disposed.replace(true) {
            return;
        }
        self.mouse_device_hints.borrow_mut().clear();
        self.page.unsubscribe_input_events();
        self.text_input_method.dispose();
    }

    fn active_top_level(&self) -> Option<Rc<dyn IInputTopLevel>> {
        if self.disposed.get() {
            return None;
        }
        let tl = self.top_level_impl.upgrade()?;
        tl.has_input_listener().then_some(tl)
    }

    fn mouse_device_hint(&self, pointer_id: i64) -> Option<Rc<dyn Any>> {
        if let Some(existing) = self
            .mouse_device_hints
            .borrow()
            .iter()
            .find(|(id, _)| *id == pointer_id)
            .map(|(_, hint)| hint.clone())
        {
            return Some(existing);
        }
        let factory = MOUSE_DEVICE_HINT_FACTORY.with(|slot| slot.borrow().clone())?;
        let hint = factory(pointer_id, self.container.clone());
        self.mouse_device_hints.borrow_mut().push((pointer_id, hint.clone()));
        Some(hint)
    }

    fn create_raw_pointer(
        offset_x: f64,
        offset_y: f64,
        pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        twist: f64,
    ) -> RawPointerPoint {
        Self::create_raw_pointer_with_contact(offset_x, offset_y, pressure, tilt_x, tilt_y, twist, 0.0, 0.0)
    }

    #[allow(clippy::too_many_arguments)]
    fn create_raw_pointer_with_contact(
        offset_x: f64,
        offset_y: f64,
        pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        twist: f64,
        contact_width: f64,
        contact_height: f64,
    ) -> RawPointerPoint {
        let mut point = RawPointerPoint::new();
        point.position = Point::new(offset_x, offset_y);
        point.pressure = pressure as f32;
        point.x_tilt = tilt_x as f32;
        point.y_tilt = tilt_y as f32;
        point.twist = twist as f32;
        if contact_width.is_finite()
            && contact_height.is_finite()
            && (contact_width > 0.0 || contact_height > 0.0)
        {
            let width = contact_width.max(0.0);
            let height = contact_height.max(0.0);
            point.set_contact_rect(Rect::new(offset_x - width * 0.5, offset_y - height * 0.5, width, height));
        }
        point
    }

    /// Whether the modifiers of a key event make it a command rather than a
    /// character: Meta, or Control without Alt.
    fn is_command_chord(modifier: i32) -> bool {
        let modifiers = Self::to_raw_input_modifiers(modifier);
        modifiers.contains(RawInputModifiers::META)
            || (modifiers.contains(RawInputModifiers::CONTROL) && !modifiers.contains(RawInputModifiers::ALT))
    }

    fn to_raw_input_modifiers(modifier: i32) -> RawInputModifiers {
        RawInputModifiers::from_bits_retain(modifier)
    }

    fn pointer_move_type(pointer_type: &str) -> RawPointerEventType {
        match pointer_type {
            "touch" => RawPointerEventType::TouchUpdate,
            _ => RawPointerEventType::Move,
        }
    }

    fn pointer_down_type(pointer_type: &str, buttons: i32) -> RawPointerEventType {
        match pointer_type {
            "touch" => RawPointerEventType::TouchBegin,
            _ => match buttons {
                0 => RawPointerEventType::LeftButtonDown,
                1 => RawPointerEventType::MiddleButtonDown,
                2 => RawPointerEventType::RightButtonDown,
                3 => RawPointerEventType::XButton1Down,
                4 => RawPointerEventType::XButton2Down,
                5 => RawPointerEventType::XButton1Down, // should be pen eraser button,
                _ => RawPointerEventType::Move,
            },
        }
    }

    fn pointer_up_type(pointer_type: &str, buttons: i32) -> RawPointerEventType {
        match pointer_type {
            "touch" => RawPointerEventType::TouchEnd,
            _ => match buttons {
                0 => RawPointerEventType::LeftButtonUp,
                1 => RawPointerEventType::MiddleButtonUp,
                2 => RawPointerEventType::RightButtonUp,
                3 => RawPointerEventType::XButton1Up,
                4 => RawPointerEventType::XButton2Up,
                5 => RawPointerEventType::XButton1Up, // should be pen eraser button,
                _ => RawPointerEventType::Move,
            },
        }
    }

    /// The points of the numbers the page sends for the coalesced events of
    /// a pointer move, without the last one.
    fn decode_coalesced_events(points_props: &[f64]) -> Vec<RawPointerPoint> {
        let points_count = points_props.len() / ITEMS_PER_POINT;

        // Skip the last one, as it is already processed point.
        points_props
            .chunks_exact(ITEMS_PER_POINT)
            .take(points_count.saturating_sub(1))
            .map(|props| Self::create_raw_pointer(props[0], props[1], props[2], props[3], props[4], props[5]))
            .collect()
    }

    /// The wheel delta of the framework for the deltas of a wheel event of
    /// the page.
    fn wheel_delta(delta_x: f64, delta_y: f64, delta_mode: i32, page_size: Size) -> Vector {
        match delta_mode {
            DOM_DELTA_LINE => Vector::new(-(delta_x / LINES_PER_WHEEL_DELTA), -(delta_y / LINES_PER_WHEEL_DELTA)),
            DOM_DELTA_PAGE => Vector::new(
                -(delta_x * page_size.width / PIXELS_PER_WHEEL_DELTA),
                -(delta_y * page_size.height / PIXELS_PER_WHEEL_DELTA),
            ),
            _ => Vector::new(-(delta_x / PIXELS_PER_WHEEL_DELTA), -(delta_y / PIXELS_PER_WHEEL_DELTA)),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn on_pointer_move(
        &self,
        pointer_type: &str,
        pointer_id: i64,
        offset_x: f64,
        offset_y: f64,
        pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        twist: f64,
        modifier: i32,
        event_age: f64,
        args_obj: JsObject,
    ) -> bool {
        self.on_pointer_move_with_contact(
            pointer_type,
            pointer_id,
            offset_x,
            offset_y,
            pressure,
            tilt_x,
            tilt_y,
            twist,
            0.0,
            0.0,
            modifier,
            event_age,
            args_obj,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn on_pointer_move_with_contact(
        &self,
        pointer_type: &str,
        pointer_id: i64,
        offset_x: f64,
        offset_y: f64,
        pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        twist: f64,
        contact_width: f64,
        contact_height: f64,
        modifier: i32,
        event_age: f64,
        args_obj: JsObject,
    ) -> bool {
        let point = Self::create_raw_pointer_with_contact(
            offset_x,
            offset_y,
            pressure,
            tilt_x,
            tilt_y,
            twist,
            contact_width,
            contact_height,
        );
        let type_ = Self::pointer_move_type(pointer_type);

        #[cfg(target_arch = "wasm32")]
        let has_event_obj = !(args_obj.is_null() || args_obj.is_undefined());
        #[cfg(not(target_arch = "wasm32"))]
        let has_event_obj = true;

        let (args_cell, coalesced_events) = if !has_event_obj {
            (None, None)
        } else {
            let args_cell = Rc::new(Cell::new(Some(args_obj)));
            let coalesced_events: IntermediatePoints = {
                let args_obj = args_cell.clone();
                let this = self.weak_self.clone();
                let get_points: Box<dyn FnOnce() -> Option<Vec<RawPointerPoint>>> = Box::new(move || {
                    let args_obj = args_obj.take();
                    let (Some(this), Some(args_obj)) = (this.upgrade(), args_obj) else {
                        return Some(Vec::new());
                    };

                    // To minimize interop usage, we resolve all points properties in a single call.
                    let points_props = this.page.get_coalesced_events(&args_obj);
                    Some(Self::decode_coalesced_events(&points_props))
                });
                Rc::new(LazyCell::new(get_points))
            };
            (Some(args_cell), Some(coalesced_events))
        };

        let handled = self.raw_pointer_event(
            type_,
            pointer_type,
            point,
            Self::to_raw_input_modifiers(modifier),
            pointer_id,
            coalesced_events,
            event_age,
        );

        if let Some(args_cell) = args_cell {
            drop(args_cell.take());
        }

        handled
    }

    #[allow(clippy::too_many_arguments)]
    pub fn on_pointer_down(
        &self,
        pointer_type: &str,
        pointer_id: i64,
        buttons: i32,
        offset_x: f64,
        offset_y: f64,
        pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        twist: f64,
        modifier: i32,
        event_age: f64,
    ) -> bool {
        self.on_pointer_down_with_contact(
            pointer_type,
            pointer_id,
            buttons,
            offset_x,
            offset_y,
            pressure,
            tilt_x,
            tilt_y,
            twist,
            0.0,
            0.0,
            modifier,
            event_age,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn on_pointer_down_with_contact(
        &self,
        pointer_type: &str,
        pointer_id: i64,
        buttons: i32,
        offset_x: f64,
        offset_y: f64,
        pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        twist: f64,
        contact_width: f64,
        contact_height: f64,
        modifier: i32,
        event_age: f64,
    ) -> bool {
        let type_ = Self::pointer_down_type(pointer_type, buttons);
        if pointer_type == "touch" {
            let mut active = self.active_touches.borrow_mut();
            if !active.contains(&pointer_id) {
                active.push(pointer_id);
            }
        }

        let point = Self::create_raw_pointer_with_contact(
            offset_x,
            offset_y,
            pressure,
            tilt_x,
            tilt_y,
            twist,
            contact_width,
            contact_height,
        );
        self.raw_pointer_event(type_, pointer_type, point, Self::to_raw_input_modifiers(modifier), pointer_id, None, event_age)
    }

    /// A touch that the page reports as primary went down: cancel any stale active touches first.
    pub fn on_touch_sequence_start(&self, pointer_id: i64) {
        let stale: Vec<i64> = self.active_touches.borrow().iter().copied().filter(|id| *id != pointer_id).collect();
        for id in stale {
            self.on_pointer_cancel("touch", id, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0, 0.0);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn on_pointer_up(
        &self,
        pointer_type: &str,
        pointer_id: i64,
        buttons: i32,
        offset_x: f64,
        offset_y: f64,
        pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        twist: f64,
        modifier: i32,
        event_age: f64,
    ) -> bool {
        self.on_pointer_up_with_contact(
            pointer_type,
            pointer_id,
            buttons,
            offset_x,
            offset_y,
            pressure,
            tilt_x,
            tilt_y,
            twist,
            0.0,
            0.0,
            modifier,
            event_age,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn on_pointer_up_with_contact(
        &self,
        pointer_type: &str,
        pointer_id: i64,
        buttons: i32,
        offset_x: f64,
        offset_y: f64,
        pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        twist: f64,
        contact_width: f64,
        contact_height: f64,
        modifier: i32,
        event_age: f64,
    ) -> bool {
        let type_ = Self::pointer_up_type(pointer_type, buttons);
        if pointer_type == "touch" {
            self.active_touches.borrow_mut().retain(|id| *id != pointer_id);
        }

        let point = Self::create_raw_pointer_with_contact(
            offset_x,
            offset_y,
            pressure,
            tilt_x,
            tilt_y,
            twist,
            contact_width,
            contact_height,
        );
        self.raw_pointer_event(type_, pointer_type, point, Self::to_raw_input_modifiers(modifier), pointer_id, None, event_age)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn on_pointer_cancel(
        &self,
        pointer_type: &str,
        pointer_id: i64,
        offset_x: f64,
        offset_y: f64,
        pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        twist: f64,
        modifier: i32,
        event_age: f64,
    ) -> bool {
        self.on_pointer_cancel_with_contact(
            pointer_type,
            pointer_id,
            offset_x,
            offset_y,
            pressure,
            tilt_x,
            tilt_y,
            twist,
            0.0,
            0.0,
            modifier,
            event_age,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn on_pointer_cancel_with_contact(
        &self,
        pointer_type: &str,
        pointer_id: i64,
        offset_x: f64,
        offset_y: f64,
        pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        twist: f64,
        contact_width: f64,
        contact_height: f64,
        modifier: i32,
        event_age: f64,
    ) -> bool {
        if pointer_type == "touch" {
            self.active_touches.borrow_mut().retain(|id| *id != pointer_id);
            let point = Self::create_raw_pointer_with_contact(
                offset_x,
                offset_y,
                pressure,
                tilt_x,
                tilt_y,
                twist,
                contact_width,
                contact_height,
            );
            self.raw_pointer_event(
                RawPointerEventType::TouchCancel,
                pointer_type,
                point,
                Self::to_raw_input_modifiers(modifier),
                pointer_id,
                None,
                event_age,
            );
        }

        false
    }

    /// A non-touch pointer left the view element (`pointerleave`).
    pub fn on_pointer_leave(
        &self,
        pointer_type: &str,
        pointer_id: i64,
        offset_x: f64,
        offset_y: f64,
        modifier: i32,
        event_age: f64,
    ) -> bool {
        if pointer_type == "touch" {
            return false;
        }
        let point = Self::create_raw_pointer(offset_x, offset_y, 0.0, 0.0, 0.0, 0.0);
        self.raw_pointer_event(
            RawPointerEventType::LeaveWindow,
            pointer_type,
            point,
            Self::to_raw_input_modifiers(modifier),
            pointer_id,
            None,
            event_age,
        )
    }

    /// The wheel turned; `delta_mode` is the unit of the deltas
    /// (`WheelEvent.deltaMode`).
    pub fn on_wheel(
        &self,
        offset_x: f64,
        offset_y: f64,
        delta_x: f64,
        delta_y: f64,
        delta_mode: i32,
        modifier: i32,
    ) -> bool {
        let page_size = if delta_mode == DOM_DELTA_PAGE {
            self.top_level_impl.upgrade().map_or(Size::new(0.0, 0.0), |top_level| top_level.page_size())
        } else {
            Size::new(0.0, 0.0)
        };

        self.raw_mouse_wheel_event(
            Point::new(offset_x, offset_y),
            Self::wheel_delta(delta_x, delta_y, delta_mode, page_size),
            Self::to_raw_input_modifiers(modifier),
        )
    }

    /// A drag operation of the page entered, moved over, left or dropped on
    /// the element of the top-level.
    pub fn on_drag_event(
        &self,
        type_: &str,
        offset_x: f64,
        offset_y: f64,
        modifiers: i32,
        data_transfer: &JsObject,
        items: JsObject,
    ) -> bool {
        if matches!(type_, "dragenter" | "dragover" | "dragleave" | "drop") {
            Dispatcher::ui_thread().start_local(async {
                let _ = ferro_module::import_storage().await;
            });
        }

        let effect_allowed = input_helper::get_effect_allowed(data_transfer);
        let (handled, drop_effect) = self.on_drag_event_core(
            type_,
            offset_x,
            offset_y,
            modifiers,
            effect_allowed.as_deref().unwrap_or("none"),
            JsReadableDataItems::new(items),
        );
        if let Some(drop_effect) = drop_effect {
            input_helper::set_drop_effect(data_transfer, &Self::drop_effect_name(drop_effect));
        }
        handled
    }

    /// See [`on_drag_event`](Self::on_drag_event): whether the event was
    /// handled, and the effect to show when the event was raised.
    pub(crate) fn on_drag_event_core(
        &self,
        type_: &str,
        offset_x: f64,
        offset_y: f64,
        modifiers: i32,
        effect_allowed_str: &str,
        items: Rc<dyn IReadableDataItems>,
    ) -> (bool, Option<DragDropEffects>) {
        let event_type = match type_ {
            "dragenter" => RawDragEventType::DragEnter,
            "dragover" => RawDragEventType::DragOver,
            "dragleave" => RawDragEventType::DragLeave,
            "drop" => RawDragEventType::Drop,
            _ => return (false, None),
        };

        let position = Point::new(offset_x, offset_y);
        let effect_allowed_str = effect_allowed_str.to_ascii_lowercase();
        let mut effect_allowed = DragDropEffects::NONE;

        if effect_allowed_str.contains("copy") {
            effect_allowed |= DragDropEffects::COPY;
        }
        if effect_allowed_str.contains("link") {
            effect_allowed |= DragDropEffects::LINK;
        }
        if effect_allowed_str.contains("move") {
            effect_allowed |= DragDropEffects::MOVE;
        }
        if effect_allowed_str == "all" || effect_allowed_str == "uninitialized" {
            effect_allowed |= DragDropEffects::MOVE | DragDropEffects::COPY | DragDropEffects::LINK;
        }
        if effect_allowed == DragDropEffects::NONE {
            return (false, None);
        }

        let data_transfer: Rc<dyn IDataTransfer> = BrowserDragDataTransfer::new(items);
        let Some(drop_effect) = self.raw_drag_event(
            event_type,
            position,
            Self::to_raw_input_modifiers(modifiers),
            data_transfer,
            effect_allowed,
        ) else {
            return (false, None);
        };

        let handled = matches!(event_type, RawDragEventType::Drop | RawDragEventType::DragOver)
            && drop_effect != DragDropEffects::NONE;
        (handled, Some(drop_effect))
    }

    fn drop_effect_name(effects: DragDropEffects) -> String {
        if effects == DragDropEffects::NONE {
            return "none".to_string();
        }

        let mut names = Vec::new();
        for (flag, name) in
            [(DragDropEffects::COPY, "copy"), (DragDropEffects::MOVE, "move"), (DragDropEffects::LINK, "link")]
        {
            if effects.contains(flag) {
                names.push(name.to_string());
            }
        }
        let unknown = effects.bits() & !(DragDropEffects::COPY | DragDropEffects::MOVE | DragDropEffects::LINK).bits();
        if unknown != 0 {
            return effects.bits().to_string();
        }
        names.join(", ")
    }

    /// A key went down.
    pub fn on_key_down(&self, code: Option<&str>, key: Option<&str>, modifier: i32) -> bool {
        let (code, key) = (code.unwrap_or_default(), key.unwrap_or_default());
        let composing = self.text_input_method.is_composing();
        let mut handled =
            self.raw_keyboard_event(RawKeyEventType::KeyDown, code, key, Self::to_raw_input_modifiers(modifier));

        if !handled
            && !composing
            && !self.text_input_method.is_composing()
            && key.encode_utf16().count() == 1
            && !Self::is_command_chord(modifier)
        {
            handled = self.raw_text_event(key);
        }

        handled
    }

    /// A key went up; see [`on_key_down`](Self::on_key_down).
    pub fn on_key_up(&self, code: Option<&str>, key: Option<&str>, modifier: i32) -> bool {
        let (code, key) = (code.unwrap_or_default(), key.unwrap_or_default());
        self.raw_keyboard_event(RawKeyEventType::KeyUp, code, key, Self::to_raw_input_modifiers(modifier))
    }

    /// A browser Gamepad API button or stick direction transitioned.
    pub fn on_gamepad_key(&self, is_down: bool, code: Option<&str>, key: Option<&str>) -> bool {
        let (code, key) = (code.unwrap_or_default(), key.unwrap_or_default());
        let type_ = if is_down { RawKeyEventType::KeyDown } else { RawKeyEventType::KeyUp };
        self.raw_key_event(type_, code, key, RawInputModifiers::NONE, KeyDeviceType::Gamepad)
    }

    fn raw_pointer_event(
        &self,
        event_type: RawPointerEventType,
        pointer_type: &str,
        point: RawPointerPoint,
        modifiers: RawInputModifiers,
        pointer_id: i64,
        intermediate_points: Option<IntermediatePoints>,
        event_age: f64,
    ) -> bool {
        let Some(top_level) = self.active_top_level() else {
            return false;
        };
        let timestamp = self.event_timestamp(event_age);
        let window_id = top_level.window_id();

        let event = if pointer_type == "touch" {
            Rc::new(PlatformRawInputEvent::new(
                window_id,
                InputDeviceId::PRIMARY,
                InputDeviceKind::Touch,
                timestamp,
                PlatformRawInputEventKind::Touch(PlatformRawTouchEvent {
                    event_type,
                    point,
                    raw_pointer_id: pointer_id,
                    input_modifiers: modifiers,
                    intermediate_points,
                    platform_event_cookie: None,
                    platform_cookie_data: None,
                }),
            ))
        } else {
            let (device_id, device_kind, hint) = if pointer_type == "pen" {
                (InputDeviceId::PRIMARY, InputDeviceKind::Pen, None)
            } else {
                (InputDeviceId::new(pointer_id as u64), InputDeviceKind::Mouse, self.mouse_device_hint(pointer_id))
            };
            Rc::new(
                PlatformRawInputEvent::new(
                    window_id,
                    device_id,
                    device_kind,
                    timestamp,
                    PlatformRawInputEventKind::Pointer(PlatformRawPointerEvent {
                        event_type,
                        point,
                        raw_pointer_id: pointer_id,
                        input_modifiers: modifiers,
                        intermediate_points,
                        platform_event_cookie: None,
                        platform_cookie_data: None,
                    }),
                )
                .with_device_hint(hint),
            )
        };

        top_level.dispatch_input(event.clone());
        event.handled()
    }

    fn raw_mouse_wheel_event(&self, p: Point, v: Vector, modifiers: RawInputModifiers) -> bool {
        let Some(top_level) = self.active_top_level() else {
            return false;
        };
        let event = Rc::new(PlatformRawInputEvent::new(
            top_level.window_id(),
            InputDeviceId::PRIMARY,
            InputDeviceKind::Mouse,
            self.timestamp(),
            PlatformRawInputEventKind::Wheel(PlatformRawWheelEvent::new(RawPointerPoint::at(p), v, modifiers)),
        ));
        top_level.dispatch_input(event.clone());
        event.handled()
    }

    fn raw_drag_event(
        &self,
        event_type: RawDragEventType,
        position: Point,
        modifiers: RawInputModifiers,
        data_transfer: Rc<dyn IDataTransfer>,
        drop_effect: DragDropEffects,
    ) -> Option<DragDropEffects> {
        let top_level = self.active_top_level()?;
        let event = Rc::new(PlatformRawInputEvent::new(
            top_level.window_id(),
            InputDeviceId::PRIMARY,
            InputDeviceKind::DragDrop,
            self.timestamp(),
            PlatformRawInputEventKind::Drag(PlatformRawDragEvent {
                event_type,
                location: Cell::new(position),
                data_transfer,
                effects: Cell::new(drop_effect),
                input_modifiers: modifiers,
            }),
        ));
        top_level.dispatch_input(event.clone());
        event.drag_effects()
    }

    fn raw_keyboard_event(
        &self,
        type_: RawKeyEventType,
        dom_code: &str,
        dom_key: &str,
        modifiers: RawInputModifiers,
    ) -> bool {
        self.raw_key_event(type_, dom_code, dom_key, modifiers, KeyDeviceType::Keyboard)
    }

    fn raw_key_event(
        &self,
        type_: RawKeyEventType,
        dom_code: &str,
        dom_key: &str,
        modifiers: RawInputModifiers,
        key_device_type: KeyDeviceType,
    ) -> bool {
        let Some(top_level) = self.active_top_level() else {
            return false;
        };

        let physical_key = key_interop::physical_key_from_dom_code(Some(dom_code));
        let key = key_interop::key_from_dom_key(Some(dom_key), physical_key);
        let key_symbol = key_interop::key_symbol_from_dom_key(Some(dom_key));

        let event = Rc::new(PlatformRawInputEvent::new(
            top_level.window_id(),
            InputDeviceId::PRIMARY,
            InputDeviceKind::Keyboard,
            self.timestamp(),
            PlatformRawInputEventKind::Key(PlatformRawKeyEvent {
                event_type: type_,
                key,
                modifiers,
                physical_key,
                key_device_type,
                key_symbol,
                key_text: None,
                alternate_key_text: None,
                consumed_modifiers: None,
                platform_key_info: None,
                platform_event_cookie: None,
                platform_cookie_data: None,
            }),
        ));

        top_level.dispatch_input(event.clone());
        event.handled()
    }

    pub(crate) fn raw_text_event(&self, text: &str) -> bool {
        self.dispatch_text_event(text, false)
    }

    pub(crate) fn composition_text_event(&self, text: &str) -> bool {
        self.dispatch_text_event(text, true)
    }

    fn dispatch_text_event(&self, text: &str, from_input_method: bool) -> bool {
        let Some(top_level) = self.active_top_level() else {
            return false;
        };
        let event = Rc::new(PlatformRawInputEvent::new(
            top_level.window_id(),
            InputDeviceId::PRIMARY,
            InputDeviceKind::Keyboard,
            self.timestamp(),
            PlatformRawInputEventKind::Text(PlatformRawTextEvent {
                text: text.to_string(),
                from_input_method,
                input_method_commit: None,
            }),
        ));
        top_level.dispatch_input(event.clone());
        event.handled()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browser_text_input_method::ITextInputPage;
    use ferroui_windowing_contracts::input::{Key, PhysicalKey};

    struct TestTopLevel {
        window_id: WindowId,
        listening: Cell<bool>,
        events: RefCell<Vec<Rc<PlatformRawInputEvent>>>,
        points: RefCell<Vec<Option<Vec<RawPointerPoint>>>>,
        handle: Cell<bool>,
        read_points: Cell<bool>,
        drag_effects: Cell<Option<DragDropEffects>>,
        page_size: Size,
    }

    impl IInputTopLevel for TestTopLevel {
        fn window_id(&self) -> WindowId {
            self.window_id
        }

        fn has_input_listener(&self) -> bool {
            self.listening.get()
        }

        fn dispatch_input(&self, args: Rc<PlatformRawInputEvent>) {
            if self.handle.get() {
                args.set_handled(true);
            }
            if let Some(effects) = self.drag_effects.get() {
                args.set_drag_effects(effects);
            }
            if self.read_points.get() {
                let points = match args.kind() {
                    PlatformRawInputEventKind::Pointer(p) => {
                        p.intermediate_points.as_ref().and_then(|pts| (**pts).clone())
                    }
                    PlatformRawInputEventKind::Touch(t) => {
                        t.intermediate_points.as_ref().and_then(|pts| (**pts).clone())
                    }
                    _ => None,
                };
                self.points.borrow_mut().push(points);
            }
            self.events.borrow_mut().push(args);
        }

        fn page_size(&self) -> Size {
            self.page_size
        }
    }

    #[derive(Default)]
    struct PageLog {
        calls: RefCell<Vec<String>>,
        coalesced: RefCell<Vec<f64>>,
    }

    struct RecordingPage(Rc<PageLog>);

    impl IInputPage for RecordingPage {
        fn subscribe_input_events(&self, top_level_id: i32) {
            self.0.calls.borrow_mut().push(format!("subscribe {top_level_id}"));
        }

        fn unsubscribe_input_events(&self) {
            self.0.calls.borrow_mut().push("unsubscribe".to_string());
        }

        fn get_coalesced_events(&self, _pointer_event: &JsObject) -> Vec<f64> {
            self.0.calls.borrow_mut().push("coalesced".to_string());
            self.0.coalesced.borrow().clone()
        }
    }

    struct RecordingCapture(Rc<PageLog>);

    impl IPointerCapture for RecordingCapture {
        fn set_pointer_capture(&self, pointer_id: i64) {
            self.0.calls.borrow_mut().push(format!("capture {pointer_id}"));
        }

        fn release_pointer_capture(&self, pointer_id: i64) {
            self.0.calls.borrow_mut().push(format!("release {pointer_id}"));
        }
    }

    struct SilentTextInputPage;

    impl ITextInputPage for SilentTextInputPage {
        fn hide_input_element(&self) {}
        fn show_input_element(&self) {}
        fn focus_input_element(&self) {}
        fn focus_container_element(&self) {}
        fn clear_input_element(&self) {}
        fn set_surrounding_text(&self, _text: &str, _start: i32, _end: i32) {}
        fn set_selection(&self, _start: i32, _end: i32) {}
        fn set_input_masked(&self, _masked: bool) {}
        fn set_accessible(&self, _accessible: bool) -> bool {
            false
        }
        fn has_text_input_element(&self) -> bool {
            false
        }
        fn use_text_input_element(&self, _text_input: bool) {}
        fn clear_text_input_element(&self, _revision: u32) {}
        fn set_text_input_state(&self, _text: &str, _anchor: i32, _active: i32, _revision: u32) {}
        fn set_input_options(&self, _: &crate::browser_text_input_options::BrowserTextInputOptions) {}
        fn set_input_element_options(&self, _: &crate::browser_text_input_options::BrowserTextInputOptions) {}
        fn set_bounds(&self, _x: i32, _y: i32, _width: i32, _height: i32, _caret: i32) {}
        fn selection_start(&self) -> i32 {
            0
        }
        fn selection_end(&self) -> i32 {
            0
        }
    }

    struct Fixture {
        handler: Rc<BrowserInputHandler>,
        top_level: Rc<TestTopLevel>,
        page: Rc<PageLog>,
    }

    impl Fixture {
        fn new(listening: bool) -> Self {
            let top_level = Rc::new(TestTopLevel {
                window_id: WindowId::next(),
                listening: Cell::new(listening),
                events: RefCell::new(Vec::new()),
                points: RefCell::new(Vec::new()),
                handle: Cell::new(false),
                read_points: Cell::new(false),
                drag_effects: Cell::new(None),
                page_size: Size::new(800.0, 600.0),
            });
            let page = Rc::new(PageLog::default());
            let weak: Weak<TestTopLevel> = Rc::downgrade(&top_level);
            let handler = BrowserInputHandler::with_page(
                weak,
                Box::new(RecordingPage(page.clone())),
                Rc::new(RecordingCapture(page.clone())),
                Box::new(SilentTextInputPage),
                42,
            );
            Self { handler, top_level, page }
        }
    }

    #[test]
    fn wheel_deltas_scale_by_mode() {
        let page = Size::new(800.0, 600.0);
        assert_eq!(Vector::new(-1.0, -2.0), BrowserInputHandler::wheel_delta(50.0, 100.0, DOM_DELTA_PIXEL, page));
        assert_eq!(Vector::new(-1.0, -2.0), BrowserInputHandler::wheel_delta(3.0, 6.0, DOM_DELTA_LINE, page));
        assert_eq!(Vector::new(-16.0, -12.0), BrowserInputHandler::wheel_delta(1.0, 1.0, DOM_DELTA_PAGE, page));
    }

    #[test]
    fn key_down_emits_key_and_character_text_events() {
        let fixture = Fixture::new(true);
        assert!(!fixture.handler.on_key_down(Some("KeyA"), Some("a"), 0));
        let events = fixture.top_level.events.borrow();
        assert_eq!(2, events.len());
        match events[0].kind() {
            PlatformRawInputEventKind::Key(k) => {
                assert_eq!(RawKeyEventType::KeyDown, k.event_type);
                assert_eq!(Key::A, k.key);
                assert_eq!(PhysicalKey::A, k.physical_key);
            }
            _ => panic!("expected key event"),
        }
        match events[1].kind() {
            PlatformRawInputEventKind::Text(t) => {
                assert_eq!("a", t.text);
                assert!(!t.from_input_method);
            }
            _ => panic!("expected text event"),
        }
    }

    #[test]
    fn command_chord_suppresses_text_event() {
        let fixture = Fixture::new(true);
        fixture.handler.on_key_down(Some("KeyR"), Some("r"), RawInputModifiers::CONTROL.bits());
        assert_eq!(1, fixture.top_level.events.borrow().len());
    }

    #[test]
    fn pointer_touch_and_coalesced_events_dispatch_standalone() {
        let fixture = Fixture::new(true);
        fixture.top_level.read_points.set(true);
        *fixture.page.coalesced.borrow_mut() = vec![1.0, 2.0, 0.5, 0.0, 0.0, 0.0, 3.0, 4.0, 0.5, 0.0, 0.0, 0.0];

        fixture.handler.on_pointer_move("mouse", 9, 3.0, 4.0, 0.5, 0.0, 0.0, 0.0, 0, 0.0, JsObject::NULL);
        fixture.handler.on_pointer_down("touch", 11, 0, 10.0, 20.0, 0.8, 0.0, 0.0, 0.0, 0, 0.0);
        fixture.handler.on_touch_sequence_start(12);

        let events = fixture.top_level.events.borrow();
        assert_eq!(3, events.len());
        assert_eq!(InputDeviceKind::Mouse, events[0].device_kind());
        assert_eq!(InputDeviceKind::Touch, events[1].device_kind());
        assert!(matches!(events[2].kind(), PlatformRawInputEventKind::Touch(t) if t.event_type == RawPointerEventType::TouchCancel));
        let pts = fixture.top_level.points.borrow();
        assert_eq!(1, pts[0].as_ref().unwrap().len());
    }

    #[test]
    fn without_listener_or_after_dispose_nothing_dispatches() {
        let fixture = Fixture::new(false);
        assert!(!fixture.handler.on_key_down(Some("KeyA"), Some("a"), 0));
        assert!(fixture.top_level.events.borrow().is_empty());

        fixture.top_level.listening.set(true);
        fixture.handler.dispose();
        assert!(!fixture.handler.on_key_down(Some("KeyA"), Some("a"), 0));
        assert!(fixture.top_level.events.borrow().is_empty());
        assert!(fixture.page.calls.borrow().iter().any(|c| c == "unsubscribe"));
    }
}
