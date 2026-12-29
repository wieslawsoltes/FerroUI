//! Shared theme-aware UI helpers and raw-input diagnostic utilities for the
//! input device showcase pages in the `Interaction` section.

use ferroui_base::input::raw::{
    IRawInputEventArgs, RawKeyEventArgs, RawKeyEventType, RawPointerEventArgs, RawPointerEventType, RawPointerPoint,
    RawTouchEventArgs,
};
use ferroui_base::input::{
    IInputDevice, IKeyboardDevice, InputElement, InputManager, Key, KeyDeviceType, PenDevice, PhysicalKey,
    RawInputModifiers, TouchDevice,
};
use ferroui_base::layout::{HorizontalAlignment, Orientation, VerticalAlignment};
use ferroui_base::media::{FontFamily, FontWeight, TextWrapping};
use ferroui_base::reactive::{IDisposable, IObserver};
use ferroui_base::{
    BoxedValue, CornerRadius, FerroLocator, FerroProperty, LocatorExtensions, Point, Ref, StyledElement, Thickness,
    Visual,
};
use ferroui_controls::{
    Border, Button, ComboBox, ContentPage, Control, ScrollViewer, StackPanel, TextBlock, TopLevel, WrapPanel,
};
use ferroui_markup_xaml::markup_extensions::DynamicResourceExtension;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

/// Binds a property on `target` to a catalog theme resource (`CatalogCardBackground`, etc.)
/// so the control updates automatically across Light, Dark, and High Contrast variants.
pub(crate) fn bind_resource(target: &StyledElement, property: &'static FerroProperty, key: &str) {
    let resource = DynamicResourceExtension::with_resource_key(Some(Rc::new(key.to_owned()) as BoxedValue));
    target.bind_binding(property, &*resource.as_binding());
}

pub(crate) fn boxed_text(value: &str) -> BoxedValue {
    Rc::new(value.to_owned()) as BoxedValue
}

pub(crate) fn text(value: &str, size: f64, weight: FontWeight) -> Ref<TextBlock> {
    let block = TextBlock::new();
    block.set_text(Some(value));
    block.set_font_size(size);
    block.set_font_weight(weight);
    block.set_text_wrapping(TextWrapping::Wrap);
    block
}

pub(crate) fn subtle_text(value: &str, size: f64) -> Ref<TextBlock> {
    let block = text(value, size, FontWeight::Normal);
    bind_resource(&block, TextBlock::foreground_property().as_property(), "CatalogSubtleForeground");
    block
}

pub(crate) fn mono_text(value: &str, size: f64) -> Ref<TextBlock> {
    let block = text(value, size, FontWeight::Normal);
    block.set_font_family(FontFamily::new("monospace"));
    block
}

pub(crate) fn action_button(label: &str) -> Ref<Button> {
    let button = Button::new();
    button.set_content(Some(boxed_text(label)));
    button.set_padding(Thickness::new(12.0, 6.0, 12.0, 6.0));
    button
}

pub(crate) fn combo_box(items: &[&str], selected: i32) -> Ref<ComboBox> {
    let combo = ComboBox::new();
    for item in items {
        combo.items().add(Some(boxed_text(item)));
    }
    combo.set_selected_index(selected);
    combo
}

/// A themed section card with a bold title, optional description, and inner content.
pub(crate) fn card(title: &str, subtitle: Option<&str>, content: &Control) -> Ref<Border> {
    let inner = StackPanel::new();
    inner.set_spacing(10.0);

    let header = StackPanel::new();
    header.set_spacing(3.0);
    header.children().add(text(title, 15.0, FontWeight::SemiBold));
    if let Some(subtitle) = subtitle {
        header.children().add(subtle_text(subtitle, 12.5));
    }
    inner.children().add(header);
    inner.children().add(content.to_ref());

    let border = Border::new();
    bind_resource(&border, Border::background_property().as_property(), "CatalogCardBackground");
    bind_resource(&border, Border::border_brush_property().as_property(), "CatalogCardBorderBrush");
    border.set_border_thickness(Thickness::uniform(1.0));
    border.set_corner_radius(CornerRadius::uniform(10.0));
    border.set_padding(Thickness::uniform(14.0));
    border.set_child(Some(inner.upcast()));
    border
}

/// A subtle recessed surface (used for telemetry tiles, stage regions, and log views).
pub(crate) fn stage_box(content: &Control, padding: Thickness) -> Ref<Border> {
    let border = Border::new();
    bind_resource(&border, Border::background_property().as_property(), "CatalogStageBackground");
    bind_resource(&border, Border::border_brush_property().as_property(), "CatalogCardBorderBrush");
    border.set_border_thickness(Thickness::uniform(1.0));
    border.set_corner_radius(CornerRadius::uniform(8.0));
    border.set_padding(padding);
    border.set_child(Some(content.to_ref()));
    border
}

/// A compact telemetry metric tile returning `(tile_border, value_text)`.
pub(crate) fn metric_tile(label: &str, initial_value: &str) -> (Ref<Border>, Ref<TextBlock>) {
    let stack = StackPanel::new();
    stack.set_spacing(2.0);
    let caption = subtle_text(label, 11.0);
    caption.set_font_weight(FontWeight::SemiBold);
    let value = text(initial_value, 13.5, FontWeight::SemiBold);
    stack.children().add(caption);
    stack.children().add(value.clone());

    let tile = stage_box(&stack.upcast(), Thickness::new(10.0, 7.0, 10.0, 7.0));
    tile.set_min_width(136.0);
    (tile, value)
}

/// A pill indicator badge whose highlight toggles between idle and active theme brushes.
pub(crate) fn status_badge(label: &str) -> (Ref<Border>, Ref<TextBlock>) {
    let block = text(label, 12.0, FontWeight::SemiBold);
    block.set_horizontal_alignment(HorizontalAlignment::Center);
    block.set_vertical_alignment(VerticalAlignment::Center);

    let border = Border::new();
    border.set_border_thickness(Thickness::uniform(1.0));
    border.set_corner_radius(CornerRadius::uniform(14.0));
    border.set_padding(Thickness::new(10.0, 4.0, 10.0, 4.0));
    border.set_child(Some(block.clone().upcast()));
    set_badge_active(&border, &block, false);
    (border, block)
}

pub(crate) fn set_badge_active(border: &Border, label: &TextBlock, active: bool) {
    if active {
        bind_resource(border, Border::background_property().as_property(), "CatalogAccentBackground");
        bind_resource(border, Border::border_brush_property().as_property(), "CatalogCardBorderBrushHover");
        bind_resource(label, TextBlock::foreground_property().as_property(), "CatalogAccentForeground");
    } else {
        bind_resource(border, Border::background_property().as_property(), "CatalogStageBackground");
        bind_resource(border, Border::border_brush_property().as_property(), "CatalogCardBorderBrush");
        bind_resource(label, TextBlock::foreground_property().as_property(), "CatalogSubtleForeground");
    }
}

/// Bounded rolling event log with a Clear button and monotonic sequence numbers.
pub(crate) struct EventLog {
    lines: RefCell<VecDeque<String>>,
    seq: Cell<u64>,
    max_lines: usize,
    output: Ref<TextBlock>,
    empty_placeholder: String,
}

impl EventLog {
    pub(crate) fn new(max_lines: usize, empty_placeholder: &str) -> (Ref<Border>, Rc<Self>) {
        let output = mono_text(empty_placeholder, 12.0);
        output.set_text_wrapping(TextWrapping::Wrap);

        let log = Rc::new(Self {
            lines: RefCell::new(VecDeque::with_capacity(max_lines)),
            seq: Cell::new(0),
            max_lines,
            output: output.clone(),
            empty_placeholder: empty_placeholder.to_owned(),
        });

        let header = WrapPanel::new();
        header.set_item_spacing(8.0);
        header.set_line_spacing(4.0);
        header.set_horizontal_alignment(HorizontalAlignment::Stretch);

        let clear = action_button("Clear log");
        let log_for_clear = Rc::downgrade(&log);
        clear.click(move |_, _| {
            if let Some(log) = log_for_clear.upgrade() {
                log.clear();
            }
        });
        header.children().add(clear);

        let scroller = ScrollViewer::new();
        scroller.set_max_height(180.0);
        scroller.set_min_height(88.0);
        scroller.set_content(Some(Control::boxed(output)));

        let stage = stage_box(&scroller.upcast(), Thickness::uniform(10.0));

        let body = StackPanel::new();
        body.set_spacing(8.0);
        body.children().add(header);
        body.children().add(stage);

        (card("Event Log", Some("Most recent events appear at the top."), &body.upcast()), log)
    }

    pub(crate) fn push(&self, entry: impl Into<String>) {
        let next = self.seq.get() + 1;
        self.seq.set(next);
        let mut lines = self.lines.borrow_mut();
        lines.push_front(format!("#{next:04}  {}", entry.into()));
        while lines.len() > self.max_lines {
            lines.pop_back();
        }
        let joined: Vec<&str> = lines.iter().map(String::as_str).collect();
        self.output.set_text(Some(&joined.join("\n")));
    }

    pub(crate) fn clear(&self) {
        self.lines.borrow_mut().clear();
        self.seq.set(0);
        self.output.set_text(Some(&self.empty_placeholder));
    }
}

/// Wraps a vertical page body inside a padded `ScrollViewer` and `ContentPage`.
pub(crate) fn page_shell(header: &str, subtitle: &str, body: Ref<StackPanel>) -> Ref<ContentPage> {
    let root = StackPanel::new();
    root.set_margin(Thickness::uniform(16.0));
    root.set_spacing(14.0);
    root.set_vertical_alignment(VerticalAlignment::Top);

    let intro = StackPanel::new();
    intro.set_spacing(4.0);
    intro.children().add(text(header, 22.0, FontWeight::SemiBold));
    intro.children().add(subtle_text(subtitle, 13.5));
    root.children().add(intro);
    root.children().add(body);

    let scroller = ScrollViewer::new();
    scroller.set_content(Some(Control::boxed(root)));

    let page = ContentPage::new();
    page.set_header(Some(boxed_text(header)));
    page.set_content(Some(Control::boxed(scroller)));
    page
}

/// Formats a focused element as `"Name (Type)"` or `"Type"` for diagnostics.
pub(crate) fn describe_element(element: Option<&InputElement>) -> String {
    match element {
        Some(el) => {
            let ty = el.get_type().name();
            match el.name().filter(|n| !n.is_empty()) {
                Some(name) => format!("{name} ({ty})"),
                None => ty.to_owned(),
            }
        }
        None => "None".to_owned(),
    }
}

/// Dispatches a raw input event through the hosting `TopLevel` (identical on Desktop,
/// Mobile, Headless, and Browser), falling back to `InputManager::instance()` when needed.
pub(crate) fn dispatch_raw_input(top_level: &TopLevel, args: Rc<dyn IRawInputEventArgs>) -> bool {
    if let Some(input) = top_level.platform_impl().and_then(|platform| platform.input()) {
        ferroui_base::input::raw::dispatch_legacy_raw_input_event(&*input, Default::default(), &args);
        return args.handled();
    }
    if let Some(manager) = InputManager::instance() {
        manager.process_input(args.clone());
        return args.handled();
    }
    false
}

/// Injects a real `KeyDown` + `KeyUp` pair through the top-level input pipeline with the
/// chosen `KeyDeviceType` (`Gamepad`, `Remote`, or `Keyboard`).
pub(crate) fn inject_raw_key(
    anchor: &Visual,
    key: Key,
    physical_key: PhysicalKey,
    device_type: KeyDeviceType,
    modifiers: RawInputModifiers,
) -> bool {
    let Some(top_level) = TopLevel::get_top_level(Some(anchor)) else {
        return false;
    };
    let Some(keyboard) = FerroLocator::current().get_service::<dyn IKeyboardDevice>() else {
        return false;
    };
    let device: Rc<dyn IInputDevice> = keyboard;
    let timestamp = ferroui_base::threading::Dispatcher::ui_thread().now().max(0) as u64;
    let root = top_level.input_root();

    let down = Rc::new(RawKeyEventArgs::new(
        device.clone(),
        timestamp,
        root.clone(),
        RawKeyEventType::KeyDown,
        key,
        modifiers,
        physical_key,
        None,
        device_type,
    ));
    let handled = dispatch_raw_input(&top_level, down);

    let up = Rc::new(RawKeyEventArgs::new(
        device,
        timestamp.saturating_add(1),
        root,
        RawKeyEventType::KeyUp,
        key,
        modifiers,
        physical_key,
        None,
        device_type,
    ));
    dispatch_raw_input(&top_level, up);
    handled
}

/// Injects a synthetic pen stroke (Down -> Move points -> Up) through a real `PenDevice`
/// and the hosting `TopLevel` input pipeline.
pub(crate) fn inject_pen_stroke(
    target: &Visual,
    points: &[(Point, f32, f32, f32, f32)],
    modifiers: RawInputModifiers,
) -> bool {
    let Some(top_level) = TopLevel::get_top_level(Some(target)) else {
        return false;
    };
    let Some(to_top) = target.transform_to_visual(&top_level) else {
        return false;
    };
    if points.is_empty() {
        return false;
    }

    let device: Rc<dyn IInputDevice> = PenDevice::new(true);
    let root = top_level.input_root();
    let base_ts = ferroui_base::threading::Dispatcher::ui_thread().now().max(0) as u64;
    let down_mods = modifiers | RawInputModifiers::LEFT_MOUSE_BUTTON;

    for (i, &(local_pos, pressure, x_tilt, y_tilt, twist)) in points.iter().enumerate() {
        let mut raw_point = RawPointerPoint::new();
        raw_point.position = local_pos.transform(to_top);
        raw_point.pressure = pressure;
        raw_point.x_tilt = x_tilt;
        raw_point.y_tilt = y_tilt;
        raw_point.twist = twist;
        raw_point.set_contact_rect(ferroui_base::Rect::new(
            raw_point.position.x - 2.0,
            raw_point.position.y - 2.0,
            4.0,
            4.0,
        ));

        let (ev_type, ev_mods) = if i == 0 {
            (RawPointerEventType::LeftButtonDown, down_mods)
        } else if i + 1 == points.len() {
            (RawPointerEventType::LeftButtonUp, modifiers)
        } else {
            (RawPointerEventType::Move, down_mods)
        };

        let args = Rc::new(RawPointerEventArgs::with_point(
            device.clone(),
            base_ts.saturating_add(i as u64 * 8),
            root.clone(),
            ev_type,
            raw_point,
            ev_mods,
        ));
        args.set_raw_pointer_id(9001);
        dispatch_raw_input(&top_level, args);
    }
    true
}

/// Injects a synthetic multi-touch gesture sequence through a real `TouchDevice` and the
/// hosting `TopLevel` input pipeline.
pub(crate) fn inject_touch_sequence(
    target: &Visual,
    steps: &[(i64, RawPointerEventType, Point, f64, f64)],
) -> bool {
    let Some(top_level) = TopLevel::get_top_level(Some(target)) else {
        return false;
    };
    let Some(to_top) = target.transform_to_visual(&top_level) else {
        return false;
    };

    let device: Rc<dyn IInputDevice> = TouchDevice::new();
    let root = top_level.input_root();
    let base_ts = ferroui_base::threading::Dispatcher::ui_thread().now().max(0) as u64;

    for (i, &(pointer_id, ev_type, local_pos, contact_w, contact_h)) in steps.iter().enumerate() {
        let pos = local_pos.transform(to_top);
        let mut raw_point = RawPointerPoint::new();
        raw_point.position = pos;
        raw_point.pressure = 0.85;
        raw_point.set_contact_rect(ferroui_base::Rect::new(
            pos.x - contact_w * 0.5,
            pos.y - contact_h * 0.5,
            contact_w,
            contact_h,
        ));

        let args = Rc::new(RawTouchEventArgs::with_point(
            device.clone(),
            base_ts.saturating_add(i as u64 * 16),
            root.clone(),
            ev_type,
            raw_point,
            RawInputModifiers::NONE,
            pointer_id,
        ));
        dispatch_raw_input(&top_level, args);
    }
    true
}

struct RawObserver<F>(F);

impl<F: Fn(&Rc<dyn IRawInputEventArgs>)> IObserver<Rc<dyn IRawInputEventArgs>> for RawObserver<F> {
    fn on_next(&self, value: Rc<dyn IRawInputEventArgs>) {
        (self.0)(&value);
    }
    fn on_error(&self, _error: Rc<dyn std::error::Error>) {}
    fn on_completed(&self) {}
}

/// Subscribes to `InputManager::post_process()` only while `host` is attached to a visual
/// tree, and disposes the subscription immediately upon detachment so no page references leak.
pub(crate) fn attach_raw_input_observer<F>(host: &Visual, callback: F)
where
    F: Fn(&Rc<dyn IRawInputEventArgs>) + 'static,
{
    let callback = Rc::new(callback);
    let subscription: Rc<RefCell<Option<Rc<dyn IDisposable>>>> = Rc::new(RefCell::new(None));

    let sub_attach = subscription.clone();
    let cb_attach = callback.clone();
    host.attached_to_visual_tree(move |_| {
        if let Some(old) = sub_attach.borrow_mut().take() {
            old.dispose();
        }
        if let Some(manager) = InputManager::instance() {
            let cb = cb_attach.clone();
            let sub = manager
                .post_process()
                .subscribe(Rc::new(RawObserver(move |args: &Rc<dyn IRawInputEventArgs>| cb(args))));
            *sub_attach.borrow_mut() = Some(sub);
        }
    })
    .detach();

    let sub_detach = subscription.clone();
    host.detached_from_visual_tree(move |_| {
        if let Some(old) = sub_detach.borrow_mut().take() {
            old.dispose();
        }
    })
    .detach();
}

/// Helper to create a labeled horizontal row inside a `WrapPanel`.
pub(crate) fn labeled_control(label: &str, control: &Control) -> Ref<StackPanel> {
    let stack = StackPanel::new();
    stack.set_orientation(Orientation::Horizontal);
    stack.set_spacing(6.0);
    stack.set_vertical_alignment(VerticalAlignment::Center);
    let txt = subtle_text(label, 12.5);
    txt.set_vertical_alignment(VerticalAlignment::Center);
    stack.children().add(txt);
    stack.children().add(control.to_ref());
    stack
}
