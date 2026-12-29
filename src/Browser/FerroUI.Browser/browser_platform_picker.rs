//! The pickers of the browser: the pickers of the input elements and of `<select>` (#1855, part
//! of #1851; docs/porting/native-os-integration.md).
//!
//! Not in the original, whose browser backend has no platform pickers. A date, a time and a color
//! are picked with the picker of an `<input type=date|time|color>`, an item of a list with the
//! menu or wheel of a `<select>`: on a phone the system's own picker (the wheels of iOS, the
//! dialogs of Android), on a desktop the browser's. The element comes from the element bridge
//! (`browser_element_bridge.rs`), placed over the control (its anchor), and its picker opens with
//! `showPicker()` within the pointer or key event that opened the control; where the browser has
//! no `showPicker()` for the element the element is armed and the picker opens with the next press
//! over the control. The value of the element's `change` completes the request; a press elsewhere
//! in the view, `dismiss` or a `cancel` of the element completes it with `None`.
//!
//! The controls use these pickers by default where the primary pointer is coarse (a phone or a
//! tablet: `(pointer: coarse)`) and keep their drawn flyouts elsewhere, unless
//! `PlatformPicker.UseSystemPicker` says otherwise. There is no font picker in a browser.

use crate::browser_element_bridge::{
    BrowserElement, BrowserElementAction, BrowserElementBridge, BrowserElementCompletion, BrowserElementEvent,
    BrowserElementKind, BrowserElementOptions,
};
use crate::browser_top_level_impl::BrowserTopLevelImpl;
use crate::interop::picker_helper;
use ferroui_platform_core::utilities::SignedDuration;
use ferroui_graphics_contracts::Color;
use ferroui_windowing_contracts::platform::{
    ColorPickRequest, DatePickRequest, IPlatformPickerImpl, ItemPickRequest, PlatformPickerKind, TimePickRequest,
};
use ferroui_platform_core::utilities::DateTime;
use ferroui_geometry::{Rect, Size};
use ferroui_windowing_contracts::platform::ITopLevelImpl;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// The value of a date input: `yyyy-mm-dd`.
pub(crate) fn format_date(date: DateTime) -> String {
    format!("{:04}-{:02}-{:02}", date.year(), date.month(), date.day())
}

/// The date of the value of a date input, at midnight.
pub(crate) fn parse_date(value: &str) -> Option<DateTime> {
    let mut parts = value.trim().splitn(3, '-');
    let year = parts.next()?.parse().ok()?;
    let month = parts.next()?.parse().ok()?;
    let day = parts.next()?.parse().ok()?;
    DateTime::try_new(year, month, day)
}

/// The value of a time input: `hh:mm`, the time of day of `time` (whole minutes).
pub(crate) fn format_time(time: SignedDuration) -> String {
    let minutes = (time.total_minutes().floor() as i64).rem_euclid(24 * 60);
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// The time of day of the value of a time input (`hh:mm` or `hh:mm:ss`), in whole minutes.
pub(crate) fn parse_time(value: &str) -> Option<SignedDuration> {
    let mut parts = value.trim().split(':');
    let hours: i32 = parts.next()?.parse().ok()?;
    let minutes: i32 = parts.next()?.parse().ok()?;
    ((0..24).contains(&hours) && (0..60).contains(&minutes)).then(|| SignedDuration::from_hms(hours, minutes, 0))
}

/// The value of a color input: `#rrggbb`; the alpha is not part of it.
pub(crate) fn format_color(color: Color) -> String {
    format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b)
}

/// The color of the value of a color input, with `alpha`, which the input does not change.
pub(crate) fn parse_color(value: &str, alpha: u8) -> Option<Color> {
    let hex = value.trim().strip_prefix('#')?;
    if hex.len() != 6 || !hex.is_ascii() {
        return None;
    }
    let channel = |index: usize| u8::from_str_radix(&hex[index..index + 2], 16).ok();
    Some(Color::from_argb(alpha, channel(0)?, channel(2)?, channel(4)?))
}

/// The options of the `<select>` of an item request: the enabled items, their index as the value.
pub(crate) fn select_options(request: &ItemPickRequest) -> Vec<(String, String)> {
    request
        .items
        .iter()
        .enumerate()
        .filter(|(_, item)| item.is_enabled)
        .map(|(index, item)| (index.to_string(), item.text.clone()))
        .collect()
}

/// The index of the item of the value of the `<select>`, when it is an enabled item.
pub(crate) fn parse_item(value: &str, items: &[bool]) -> Option<usize> {
    let index: usize = value.trim().parse().ok()?;
    items.get(index).copied().unwrap_or(false).then_some(index)
}

/// What the pickers read of the view; replaced in the tests.
pub(crate) trait IPickerView {
    fn element_bridge(&self) -> Option<Rc<BrowserElementBridge>>;
    /// The size of the view in device-independent pixels.
    fn view_size(&self) -> Size;
    /// Whether the primary pointer of the device is coarse (`(pointer: coarse)`): a phone or a
    /// tablet.
    fn is_coarse_pointer(&self) -> bool;
}

struct TopLevelView {
    top_level_id: i32,
}

impl IPickerView for TopLevelView {
    fn element_bridge(&self) -> Option<Rc<BrowserElementBridge>> {
        BrowserTopLevelImpl::try_get_top_level(self.top_level_id)?.element_bridge()
    }

    fn view_size(&self) -> Size {
        BrowserTopLevelImpl::try_get_top_level(self.top_level_id)
            .map_or(Size::default(), |top_level| top_level.client_size())
    }

    fn is_coarse_pointer(&self) -> bool {
        picker_helper::is_coarse_pointer()
    }
}

/// The open picker: the element of the bridge whose picker is shown.
struct OpenPicker {
    number: u64,
    _element: BrowserElement,
}

/// The pickers of a browser view; see the module documentation.
pub(crate) struct BrowserPlatformPicker {
    this: Weak<Self>,
    view: Box<dyn IPickerView>,
    open: RefCell<Option<OpenPicker>>,
    last: Cell<u64>,
    /// Asked once: whether the controls use these pickers by default.
    coarse_pointer: Cell<Option<bool>>,
}

impl BrowserPlatformPicker {
    pub(crate) fn new(top_level_id: i32) -> Rc<Self> {
        Self::with_view(Box::new(TopLevelView { top_level_id }))
    }

    pub(crate) fn with_view(view: Box<dyn IPickerView>) -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            this: this.clone(),
            view,
            open: RefCell::new(None),
            last: Cell::new(0),
            coarse_pointer: Cell::new(None),
        })
    }

    /// Shows the picker of an element made after `options` over `anchor`; `on_value` gets the
    /// value of its `change`, or `None` when it closed without one. Whether it is shown (or armed
    /// for the next press over the control).
    fn show(&self, anchor: Rect, options: BrowserElementOptions, on_value: Box<dyn FnOnce(Option<String>)>) -> bool {
        // One picker at a time: the one before is dismissed.
        self.dismiss();
        let Some(bridge) = self.view.element_bridge() else {
            return false;
        };
        let Some(element) = bridge.acquire_at(anchor, self.view.view_size(), &options) else {
            return false;
        };
        let number = self.last.get().wrapping_add(1);
        self.last.set(number);
        let completed = RefCell::new(Some(on_value));
        let value = RefCell::new(None::<String>);
        let weak = self.this.clone();
        let requested = element.request(BrowserElementAction::ShowPicker, move |event| match event {
            BrowserElementEvent::Changed(changed) => *value.borrow_mut() = Some(changed),
            BrowserElementEvent::Completed(completion) => {
                let picked = (completion == BrowserElementCompletion::Committed).then(|| value.borrow_mut().take());
                if let Some(picker) = weak.upgrade() {
                    picker.closed(number);
                }
                if let Some(completed) = completed.borrow_mut().take() {
                    completed(picked.flatten());
                }
            }
            BrowserElementEvent::Input(_) | BrowserElementEvent::Pressed => {}
        });
        if requested.is_err() {
            // The element is released with the lease; the handler is never called.
            return false;
        }
        *self.open.borrow_mut() = Some(OpenPicker { number, _element: element });
        true
    }

    /// The picker `number` closed: its element goes back to the bridge.
    fn closed(&self, number: u64) {
        let open = {
            let mut open = self.open.borrow_mut();
            if open.as_ref().is_some_and(|open| open.number == number) {
                open.take()
            } else {
                None
            }
        };
        drop(open);
    }
}

impl IPlatformPickerImpl for BrowserPlatformPicker {
    fn is_supported(&self, kind: PlatformPickerKind) -> bool {
        kind != PlatformPickerKind::Font
    }

    fn is_default(&self, kind: PlatformPickerKind) -> bool {
        if !self.is_supported(kind) {
            return false;
        }
        match self.coarse_pointer.get() {
            Some(coarse) => coarse,
            None => {
                let coarse = self.view.is_coarse_pointer();
                self.coarse_pointer.set(Some(coarse));
                coarse
            }
        }
    }

    fn pick_date(&self, request: DatePickRequest) -> bool {
        let mut attributes = Vec::new();
        if let Some(min) = request.min_date {
            attributes.push(("min".to_string(), format_date(min)));
        }
        if let Some(max) = request.max_date {
            attributes.push(("max".to_string(), format_date(max)));
        }
        let options = BrowserElementOptions {
            kind: BrowserElementKind::Input("date".to_string()),
            attributes,
            value: Some(format_date(request.date)),
            select_options: Vec::new(),
        };
        let completed = request.completed;
        self.show(request.anchor, options, Box::new(move |value| completed(value.as_deref().and_then(parse_date))))
    }

    fn pick_time(&self, request: TimePickRequest) -> bool {
        let mut attributes = Vec::new();
        if request.minute_increment > 1 {
            // In seconds; the picker of a phone may still offer every minute.
            attributes.push(("step".to_string(), (u32::from(request.minute_increment) * 60).to_string()));
        }
        let options = BrowserElementOptions {
            kind: BrowserElementKind::Input("time".to_string()),
            attributes,
            value: Some(format_time(request.time)),
            select_options: Vec::new(),
        };
        let completed = request.completed;
        self.show(request.anchor, options, Box::new(move |value| completed(value.as_deref().and_then(parse_time))))
    }

    fn pick_color(&self, request: ColorPickRequest) -> bool {
        let options = BrowserElementOptions {
            kind: BrowserElementKind::Input("color".to_string()),
            attributes: Vec::new(),
            value: Some(format_color(request.color)),
            select_options: Vec::new(),
        };
        let alpha = request.color.a;
        let completed = request.completed;
        self.show(
            request.anchor,
            options,
            Box::new(move |value| completed(value.as_deref().and_then(|value| parse_color(value, alpha)))),
        )
    }

    fn pick_item(&self, request: ItemPickRequest) -> bool {
        let select_options = select_options(&request);
        if select_options.is_empty() {
            return false;
        }
        let enabled: Vec<bool> = request.items.iter().map(|item| item.is_enabled).collect();
        let mut attributes = Vec::new();
        if let Some(title) = request.title.as_deref().filter(|title| !title.is_empty()) {
            attributes.push(("aria-label".to_string(), title.to_string()));
        }
        let options = BrowserElementOptions {
            kind: BrowserElementKind::Select,
            attributes,
            value: request
                .selected_index
                .filter(|index| enabled.get(*index) == Some(&true))
                .map(|index| index.to_string()),
            select_options,
        };
        let completed = request.completed;
        self.show(
            request.anchor,
            options,
            Box::new(move |value| completed(value.as_deref().and_then(|value| parse_item(value, &enabled)))),
        )
    }

    fn dismiss(&self) {
        // The element is released: its request ends and `completed` runs with `None`.
        let open = self.open.borrow_mut().take();
        drop(open);
    }

    fn is_open(&self) -> bool {
        self.open.borrow().is_some()
    }
}

#[cfg(test)]
#[path = "browser_platform_picker_tests.rs"]
mod tests;
