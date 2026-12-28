use super::PresentationSource;
use ferroui_base::input::raw::{
    IDragDropDevice, IRawInputEventArgs, InputDeviceKind, PlatformRawInputEvent,
    PlatformRawInputEventKind, RawDragEvent, RawKeyEventArgs, RawMouseWheelEventArgs, RawPointerEventArgs,
    RawPointerGestureEventArgs, RawTextInputEventArgs, RawTouchEventArgs,
};
use ferroui_base::input::text_input::TextInputMethodCommit;
#[cfg(any(not(target_os = "macos"), test, feature = "testing"))]
use ferroui_base::input::TouchDevice;
use ferroui_base::input::{
    DragDropDevice, IInputDevice, IInputRoot, InputElement, KeyboardDevice, MouseDevice, PenDevice,
};
use ferroui_base::logging::{LogArea, LogEventLevel, Logger};
use ferroui_base::threading::Dispatcher;
use ferroui_base::{FerroLocator, LocatorExtensions, Ref};
use std::rc::Rc;

impl PresentationSource {
    /// The source as the input root of its tree.
    pub fn input_root(&self) -> Rc<dyn IInputRoot> {
        self.rc()
    }

    fn resolve_input_device(&self, event: &PlatformRawInputEvent) -> Rc<dyn IInputDevice> {
        if let Some(hint) = &event.device_hint {
            if let Some(device) = hint.downcast_ref::<Rc<dyn IInputDevice>>() {
                return device.clone();
            }
        }
        let key = (event.device_kind(), event.device_id());
        if let Some((_, existing)) = self.input_devices.borrow().iter().find(|(k, _)| *k == key) {
            return existing.clone();
        }
        let device: Rc<dyn IInputDevice> = match event.device_kind() {
            InputDeviceKind::Keyboard => KeyboardDevice::instance()
                .unwrap_or_else(KeyboardDevice::new),
            InputDeviceKind::Mouse => FerroLocator::current()
                .get_service::<MouseDevice>()
                .map(|d| d as Rc<dyn IInputDevice>)
                .unwrap_or_else(|| MouseDevice::new()),
            #[cfg(any(not(target_os = "macos"), test, feature = "testing"))]
            InputDeviceKind::Touch => TouchDevice::new(),
            #[cfg(all(target_os = "macos", not(any(test, feature = "testing"))))]
            InputDeviceKind::Touch => MouseDevice::new(),
            InputDeviceKind::Pen => PenDevice::new(false),
            InputDeviceKind::DragDrop => FerroLocator::current()
                .get_service::<dyn IDragDropDevice>()
                .map(|d| d as Rc<dyn IInputDevice>)
                .unwrap_or_else(|| DragDropDevice::instance() as Rc<dyn IInputDevice>),
        };
        self.input_devices.borrow_mut().push((key, device.clone()));
        device
    }

    fn resolve_drag_drop_device(&self, event: &PlatformRawInputEvent) -> Rc<dyn IDragDropDevice> {
        if let Some(hint) = &event.device_hint {
            if let Some(device) = hint.downcast_ref::<Rc<dyn IDragDropDevice>>() {
                return device.clone();
            }
        }
        FerroLocator::current()
            .get_service::<dyn IDragDropDevice>()
            .unwrap_or_else(|| DragDropDevice::instance() as Rc<dyn IDragDropDevice>)
    }

    /// Adapts a UI-agnostic [`PlatformRawInputEvent`] into the corresponding UI
    /// [`IRawInputEventArgs`], dispatches it synchronously through the input pipeline,
    /// and writes back `handled` (and accepted `effects` for drag events).
    pub(super) fn handle_platform_input(&self, event: &PlatformRawInputEvent) {
        let root: Rc<dyn IInputRoot> = self.rc();
        let timestamp = event.timestamp();

        match event.kind() {
            PlatformRawInputEventKind::Key(k) => {
                let device = self.resolve_input_device(event);
                let args = RawKeyEventArgs::new(
                    device,
                    timestamp,
                    root,
                    k.event_type,
                    k.key,
                    k.modifiers,
                    k.physical_key,
                    k.key_symbol.clone(),
                    k.key_device_type,
                )
                .with_platform_input_event_cookie(k.platform_cookie_data.clone());
                if k.key_text.is_some() {
                    args.set_key_text(k.key_text.clone());
                }
                if k.alternate_key_text.is_some() {
                    args.set_alternate_key_text(k.alternate_key_text.clone());
                }
                if k.consumed_modifiers.is_some() {
                    args.set_consumed_modifiers(k.consumed_modifiers);
                }
                if k.platform_key_info.is_some() {
                    args.set_platform_key_info(k.platform_key_info);
                }
                args.set_handled(event.handled());
                let raw: Rc<dyn IRawInputEventArgs> = Rc::new(args);
                self.handle_input(raw.clone());
                event.set_handled(raw.handled());
            }
            PlatformRawInputEventKind::Text(t) => {
                let device = self.resolve_input_device(event);
                let mut args = RawTextInputEventArgs::new(device, timestamp, root, t.text.clone());
                if let Some(commit_any) = &t.input_method_commit {
                    if let Ok(commit) = Rc::downcast::<TextInputMethodCommit>(commit_any.clone()) {
                        args = args.with_input_method_commit(commit);
                    }
                } else if t.from_input_method {
                    args = args.with_input_method_origin();
                }
                args.set_handled(event.handled());
                let raw: Rc<dyn IRawInputEventArgs> = Rc::new(args);
                self.handle_input(raw.clone());
                event.set_handled(raw.handled());
            }
            PlatformRawInputEventKind::Pointer(p) => {
                let device = self.resolve_input_device(event);
                let args = RawPointerEventArgs::with_point(
                    device,
                    timestamp,
                    root,
                    p.event_type,
                    p.point,
                    p.input_modifiers,
                );
                args.set_raw_pointer_id(p.raw_pointer_id);
                if p.intermediate_points.is_some() {
                    args.set_intermediate_points(p.intermediate_points.clone());
                }
                if p.platform_cookie_data.is_some() {
                    args.set_platform_input_event_cookie(p.platform_cookie_data.clone());
                }
                args.set_handled(event.handled());
                let raw: Rc<dyn IRawInputEventArgs> = Rc::new(args);
                self.handle_input(raw.clone());
                event.set_handled(raw.handled());
            }
            PlatformRawInputEventKind::Wheel(w) => {
                let device = self.resolve_input_device(event);
                let mut args = RawMouseWheelEventArgs::new(
                    device,
                    timestamp,
                    root,
                    w.point.position,
                    w.delta,
                    w.input_modifiers,
                );
                if let Some(platform_delta) = w.platform_delta {
                    args = args.with_platform_delta(platform_delta);
                }
                args = args.with_platform_wheel_gesture(w);
                args.set_point(w.point);
                args.set_raw_pointer_id(w.raw_pointer_id);
                if w.platform_cookie_data.is_some() {
                    args.set_platform_input_event_cookie(w.platform_cookie_data.clone());
                }
                args.set_handled(event.handled());
                let raw: Rc<dyn IRawInputEventArgs> = Rc::new(args);
                self.handle_input(raw.clone());
                event.set_handled(raw.handled());
            }
            PlatformRawInputEventKind::Touch(t) => {
                let device = self.resolve_input_device(event);
                let args = RawTouchEventArgs::with_point(
                    device,
                    timestamp,
                    root,
                    t.event_type,
                    t.point,
                    t.input_modifiers,
                    t.raw_pointer_id,
                );
                if t.intermediate_points.is_some() {
                    args.set_intermediate_points(t.intermediate_points.clone());
                }
                if t.platform_cookie_data.is_some() {
                    args.set_platform_input_event_cookie(t.platform_cookie_data.clone());
                }
                args.set_handled(event.handled());
                let raw: Rc<dyn IRawInputEventArgs> = Rc::new(args);
                self.handle_input(raw.clone());
                event.set_handled(raw.handled());
            }
            PlatformRawInputEventKind::Gesture(g) => {
                let device = self.resolve_input_device(event);
                let args = RawPointerGestureEventArgs::new(
                    device,
                    timestamp,
                    root,
                    g.event_type,
                    g.position,
                    g.delta,
                    g.input_modifiers,
                );
                args.set_handled(event.handled());
                let raw: Rc<dyn IRawInputEventArgs> = Rc::new(args);
                self.handle_input(raw.clone());
                event.set_handled(raw.handled());
            }
            PlatformRawInputEventKind::Drag(d) => {
                let device = self.resolve_drag_drop_device(event);
                let drag = Rc::new(RawDragEvent::new(
                    device,
                    d.event_type,
                    root,
                    d.location.get(),
                    d.data_transfer.clone(),
                    d.effects.get(),
                    d.input_modifiers,
                ));
                drag.set_handled(event.handled());
                let raw: Rc<dyn IRawInputEventArgs> = drag.clone();
                self.handle_input(raw);
                d.effects.set(drag.effects());
                d.location.set(drag.location());
                event.set_handled(drag.handled());
            }
        }
    }

    /// Handles input from the platform implementation of the top-level.
    fn handle_input_core(&self, e: Rc<dyn IRawInputEventArgs>) {
        if let Some(pointer_args) = e.downcast_ref::<RawPointerEventArgs>() {
            let hit_test_element = self.root_element().input_hit_test_with(pointer_args.position(), false);
            let first_enabled_ancestor = first_enabled_ancestor(hit_test_element.clone());

            pointer_args.set_input_hit_test_result(hit_test_element, first_enabled_ancestor);
        }

        if let Some(input_manager) = &self.input_manager {
            input_manager.process_input(e);
        }
    }

    pub(super) fn handle_input(&self, e: Rc<dyn IRawInputEventArgs>) {
        if self.platform_impl().is_some() {
            let this = self.rc();
            // The dispatcher runs the callback right away (send priority);
            // it only fails when the dispatcher has shut down.
            let _ = Dispatcher::ui_thread().invoke_local(move || this.handle_input_core(e));
        } else if let Some(logger) = Logger::try_get(LogEventLevel::Warning, LogArea::CONTROL) {
            logger.log(None, "PlatformImpl is null, couldn't handle input.");
        }
    }

    /// The element keyboard input is sent to when nothing is focused.
    ///
    /// # Panics
    /// Panics when the element has been dropped.
    pub fn focus_root(&self) -> Ref<InputElement> {
        self.focus_root.upgrade().expect("the focus root of the presentation source has been dropped")
    }
}

fn first_enabled_ancestor(hit_test_element: Option<Ref<InputElement>>) -> Option<Ref<InputElement>> {
    let mut candidate = hit_test_element;
    while let Some(element) = &candidate {
        if element.is_effectively_enabled() {
            break;
        }
        candidate = element.visual_parent().and_then(|parent| parent.downcast::<InputElement>().ok());
    }
    candidate
}
