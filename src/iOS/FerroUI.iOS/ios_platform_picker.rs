//! The pickers of iOS (#1854): `UIDatePicker` for a date (the inline
//! calendar) and a time of day (the wheels), `UIColorPickerViewController`
//! for a color, `UIFontPickerViewController` for a font and `UIPickerView`
//! for one item of a list, each presented from the view's window anchored
//! at the control.
//!
//! The date and time pickers and the item wheel open in a popover beside the
//! control, on the iPhone too (as the compact date picker of UIKit opens its
//! calendar); the color and font pickers open in a popover on the iPad and
//! adapt to a sheet on the iPhone. A date is picked with a tap on a day,
//! which closes the calendar; a font with a tap on a family. The time wheels,
//! the item wheel and the color picker apply what they show when they close
//! (a tap outside the popover, a swipe down of the sheet, the close button
//! of the color picker), as the pickers of UIKit do; a picker closed without
//! a change reports nothing (`None`).

use ferroui_platform_core::utilities::{DateTime, DateTimeKind, DayOfWeek, SignedDuration};
use ferroui_rendering_contracts::media::Color;
use ferroui_windowing_contracts::platform::PickedFont;

/// `DateTime` ticks at the Unix epoch (1970-01-01).
const UNIX_EPOCH_TICKS: i64 = 621_355_968_000_000_000;
/// `DateTime` ticks per second.
const TICKS_PER_SECOND: i64 = 10_000_000;
/// Seconds in a day.
const SECONDS_PER_DAY: f64 = 86_400.0;
/// The day the time wheels show their time of day on, in seconds since the
/// Unix epoch: 2001-01-01, the reference date of Foundation. The picker
/// shows it in GMT, so the time of day is the seconds past it.
const TIME_REFERENCE_SECONDS: f64 = 978_307_200.0;

/// A value a picker reports.
#[derive(Clone, Debug, PartialEq)]
pub enum PickedValue {
    Date(DateTime),
    Time(SignedDuration),
    Color(Color),
    Font(PickedFont),
    Item(usize),
}

impl PickedValue {
    pub fn into_date(self) -> Option<DateTime> {
        match self {
            Self::Date(date) => Some(date),
            _ => None,
        }
    }

    pub fn into_time(self) -> Option<SignedDuration> {
        match self {
            Self::Time(time) => Some(time),
            _ => None,
        }
    }

    pub fn into_color(self) -> Option<Color> {
        match self {
            Self::Color(color) => Some(color),
            _ => None,
        }
    }

    pub fn into_font(self) -> Option<PickedFont> {
        match self {
            Self::Font(font) => Some(font),
            _ => None,
        }
    }

    pub fn into_item(self) -> Option<usize> {
        match self {
            Self::Item(index) => Some(index),
            _ => None,
        }
    }
}

/// The seconds since the Unix epoch of midnight GMT of the day of `date`:
/// the `NSDate` a date picker in GMT shows the day with.
pub fn date_to_seconds(date: DateTime) -> f64 {
    ((date.date().ticks() - UNIX_EPOCH_TICKS) / TICKS_PER_SECOND) as f64
}

/// The day a date picker in GMT shows at `seconds` since the Unix epoch, at
/// midnight, of the kind `kind`; nothing outside the range of `DateTime`.
pub fn seconds_to_date(seconds: f64, kind: DateTimeKind) -> Option<DateTime> {
    if !seconds.is_finite() {
        return None;
    }
    let days = (seconds / SECONDS_PER_DAY).floor();
    let ticks = (days * SECONDS_PER_DAY) as i64;
    let ticks = ticks.checked_mul(TICKS_PER_SECOND)?.checked_add(UNIX_EPOCH_TICKS)?;
    DateTime::try_from_ticks(ticks, kind)
}

/// The seconds since the Unix epoch the time wheels (in GMT) show `time` of
/// day with: whole minutes past midnight of the reference day.
pub fn time_to_seconds(time: SignedDuration) -> f64 {
    let minutes = (time.total_seconds() / 60.0).round();
    TIME_REFERENCE_SECONDS + (minutes * 60.0).rem_euclid(SECONDS_PER_DAY)
}

/// The time of day, in whole minutes, the time wheels (in GMT) show at
/// `seconds` since the Unix epoch.
pub fn seconds_to_time(seconds: f64) -> SignedDuration {
    let of_day = seconds.rem_euclid(SECONDS_PER_DAY);
    SignedDuration::from_minutes((of_day / 60.0).floor())
}

/// The minute interval of the time wheels for a minute increment: the
/// largest divisor of 60 not above it, as `UIDatePicker.minuteInterval`
/// takes only those (from 1 to 30).
pub fn minute_interval(increment: u8) -> isize {
    const DIVISORS: [u8; 11] = [1, 2, 3, 4, 5, 6, 10, 12, 15, 20, 30];
    let increment = increment.max(1);
    DIVISORS.iter().rev().copied().find(|divisor| *divisor <= increment).map_or(1, isize::from)
}

/// The identifier of the `NSCalendar` of a calendar system named as in
/// `Windows.Globalization.CalendarIdentifiers`; the Gregorian calendar for
/// one Foundation does not have.
pub fn calendar_identifier(windows_identifier: &str) -> &'static str {
    match windows_identifier {
        "HebrewCalendar" => "hebrew",
        "HijriCalendar" => "islamic-civil",
        "UmAlQuraCalendar" => "islamic-umalqura",
        "JapaneseCalendar" => "japanese",
        "PersianCalendar" => "persian",
        "TaiwanCalendar" => "roc",
        "ThaiCalendar" => "buddhist",
        "ChineseLunarCalendar" => "chinese",
        "KoreanLunarCalendar" => "dangi",
        _ => "gregorian",
    }
}

/// The `NSLocale` identifier of a culture name (`en-US` gives `en_US`), with
/// the hour cycle the time wheels show when one is asked for: 24 hours
/// (`h23`) or 12 (`h12`).
pub fn locale_identifier(culture_name: &str, is_24_hour_clock: Option<bool>) -> String {
    let mut identifier = if culture_name.is_empty() { "en_US_POSIX".to_string() } else { culture_name.replace('-', "_") };
    match is_24_hour_clock {
        Some(true) => identifier.push_str("@hours=h23"),
        Some(false) => identifier.push_str("@hours=h12"),
        None => {}
    }
    identifier
}

/// `NSCalendar.firstWeekday` of a day: 1 for Sunday to 7 for Saturday.
pub fn first_weekday(day: DayOfWeek) -> usize {
    day as usize + 1
}

/// The red, green, blue and alpha components of a color, from 0 to 1.
pub fn color_to_components(color: Color) -> [f64; 4] {
    crate::extensions::color_components(color).map(f64::from)
}

/// The color of components from 0 to 1; components outside (extended sRGB)
/// are clamped.
pub fn components_to_color([red, green, blue, alpha]: [f64; 4]) -> Color {
    let byte = |component: f64| (component.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color::from_argb(byte(alpha), byte(red), byte(green), byte(blue))
}

/// The index an item wheel shows first: the selected item, else the first
/// item that can be picked.
pub fn initial_row(enabled: &[bool], selected_index: Option<usize>) -> usize {
    selected_index
        .filter(|index| *index < enabled.len())
        .or_else(|| enabled.iter().position(|enabled| *enabled))
        .unwrap_or(0)
}

/// The row an item wheel goes to when it stops on `row`: the row itself
/// when its item can be picked, else the last row that could (`previous`),
/// else the nearest one that can.
pub fn settle_row(enabled: &[bool], row: usize, previous: Option<usize>) -> Option<usize> {
    if enabled.get(row).copied().unwrap_or(false) {
        return Some(row);
    }
    if let Some(previous) = previous.filter(|previous| enabled.get(*previous).copied().unwrap_or(false)) {
        return Some(previous);
    }
    (1..enabled.len()).find_map(|distance| {
        [row.checked_sub(distance), row.checked_add(distance)]
            .into_iter()
            .flatten()
            .find(|candidate| enabled.get(*candidate).copied().unwrap_or(false))
    })
}

#[cfg(target_os = "ios")]
pub use uikit::IosPlatformPicker;

#[cfg(target_os = "ios")]
mod uikit {
    use super::*;
    use crate::extensions::to_cg_rect;
    use crate::ferro_view::FerroView;
    use ferroui_windowing_contracts::platform::{
        ColorPickRequest, DatePickRequest, FontPickRequest, IPlatformPickerImpl, ItemPickRequest,
        PlatformPickerItem, PlatformPickerKind, TimePickRequest,
    };
    use ferroui_geometry::Rect;
    use objc2::rc::{Retained, Weak};
    use objc2::runtime::{AnyObject, NSObject, ProtocolObject};
    use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
    use objc2_core_foundation::{CGFloat, CGSize};
    use objc2_foundation::{
        NSCalendar, NSDate, NSDictionary, NSInteger, NSLocale, NSObjectProtocol, NSString, NSTimeZone,
    };
    use objc2_ui_kit::{
        UIAdaptivePresentationControllerDelegate, UIColor, UIColorPickerViewController,
        UIColorPickerViewControllerDelegate, UIControlEvents, UIDatePicker, UIDatePickerMode, UIDatePickerStyle,
        UIFontDescriptor, UIFontDescriptorFamilyAttribute, UIFontPickerViewController,
        UIFontPickerViewControllerConfiguration, UIFontPickerViewControllerDelegate, UIModalPresentationStyle,
        UIPickerView, UIPickerViewDataSource, UIPickerViewDelegate, UIPopoverPresentationControllerDelegate,
        UIPresentationController, UITraitCollection, UIView, UIViewController,
    };
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    type Completion = Box<dyn FnOnce(Option<PickedValue>)>;
    type Current = Box<dyn Fn() -> Option<PickedValue>>;

    /// A picker that is shown: what reports its value, and what UIKit
    /// refers to weakly (its delegates), kept until the next picker.
    struct Session {
        completed: RefCell<Option<Completion>>,
        /// The value a closing of the picker reports: what it shows, when
        /// that differs from what it showed first.
        current: RefCell<Option<Current>>,
        controller: RefCell<Option<Retained<UIViewController>>>,
        retained: RefCell<Vec<Retained<NSObject>>>,
    }

    impl Session {
        fn new(completed: Completion) -> Rc<Self> {
            Rc::new(Self {
                completed: RefCell::new(Some(completed)),
                current: RefCell::new(None),
                controller: RefCell::new(None),
                retained: RefCell::new(Vec::new()),
            })
        }

        fn is_open(&self) -> bool {
            self.completed.borrow().is_some()
        }

        fn keep(&self, object: Retained<NSObject>) {
            self.retained.borrow_mut().push(object);
        }

        /// Reports `value`, once.
        fn finish(&self, value: Option<PickedValue>) {
            let completed = self.completed.borrow_mut().take();
            if let Some(completed) = completed {
                completed(value);
            }
        }

        /// The user closed the picker: reports what it shows, if changed.
        fn close(&self) {
            let value = self.current.borrow().as_ref().and_then(|current| current());
            self.finish(value);
        }

        /// The user picked `value`, which closes the picker.
        fn pick(&self, value: Option<PickedValue>) {
            self.finish(value);
            self.dismiss_controller(true);
        }

        fn dismiss_controller(&self, animated: bool) {
            let controller = self.controller.borrow().clone();
            if let Some(controller) = controller {
                if controller.presentingViewController().is_some() && !controller.isBeingDismissed() {
                    controller.dismissViewControllerAnimated_completion(animated, None);
                }
            }
        }
    }

    /// The instance variables of the delegate of a presentation.
    struct PresentationIvars {
        session: std::rc::Weak<Session>,
        /// Whether the popover stays one on the iPhone.
        keep_popover: bool,
    }

    define_class!(
        // SAFETY: `NSObject` may be subclassed; the class does not
        // implement `Drop`. The methods have the signatures the protocols
        // declare.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "FerroPickerPresentationDelegate"]
        #[ivars = PresentationIvars]
        struct PresentationDelegate;

        unsafe impl NSObjectProtocol for PresentationDelegate {}

        unsafe impl UIAdaptivePresentationControllerDelegate for PresentationDelegate {
            #[unsafe(method(adaptivePresentationStyleForPresentationController:traitCollection:))]
            fn adaptive_style(
                &self,
                _controller: &UIPresentationController,
                _trait_collection: &UITraitCollection,
            ) -> UIModalPresentationStyle {
                if self.ivars().keep_popover {
                    UIModalPresentationStyle::None
                } else {
                    UIModalPresentationStyle::PageSheet
                }
            }

            #[unsafe(method(presentationControllerDidDismiss:))]
            fn did_dismiss(&self, _controller: &UIPresentationController) {
                if let Some(session) = self.ivars().session.upgrade() {
                    session.close();
                }
            }
        }

        unsafe impl UIPopoverPresentationControllerDelegate for PresentationDelegate {}
    );

    /// What a change of the value of a date picker does.
    struct DateChanged(Box<dyn Fn(&UIDatePicker)>);

    /// The session a delegate reports to.
    struct SessionRef(std::rc::Weak<Session>);

    define_class!(
        // SAFETY: as for the presentation delegate above.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "FerroDatePickerTarget"]
        #[ivars = DateChanged]
        struct DatePickerTarget;

        impl DatePickerTarget {
            /// The value of the date picker changed.
            #[unsafe(method(ferroDateChanged:))]
            fn date_changed(&self, picker: &UIDatePicker) {
                (self.ivars().0)(picker);
            }
        }

        unsafe impl NSObjectProtocol for DatePickerTarget {}
    );

    define_class!(
        // SAFETY: as for the presentation delegate above.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "FerroColorPickerDelegate"]
        #[ivars = SessionRef]
        struct ColorPickerDelegate;

        unsafe impl NSObjectProtocol for ColorPickerDelegate {}

        unsafe impl UIColorPickerViewControllerDelegate for ColorPickerDelegate {
            #[unsafe(method(colorPickerViewControllerDidFinish:))]
            fn did_finish(&self, _controller: &UIColorPickerViewController) {
                if let Some(session) = self.ivars().0.upgrade() {
                    session.close();
                }
            }
        }
    );

    /// The instance variables of the delegate of the font picker.
    struct FontPickerIvars {
        session: std::rc::Weak<Session>,
        size: Option<f64>,
    }

    define_class!(
        // SAFETY: as for the presentation delegate above.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "FerroFontPickerDelegate"]
        #[ivars = FontPickerIvars]
        struct FontPickerDelegate;

        unsafe impl NSObjectProtocol for FontPickerDelegate {}

        unsafe impl UIFontPickerViewControllerDelegate for FontPickerDelegate {
            #[unsafe(method(fontPickerViewControllerDidPickFont:))]
            fn did_pick_font(&self, controller: &UIFontPickerViewController) {
                let Some(session) = self.ivars().session.upgrade() else { return };
                let family = controller.selectedFontDescriptor().and_then(|descriptor| {
                    // SAFETY: the name of the attribute is a constant of UIKit.
                    let family = descriptor.objectForKey(unsafe { UIFontDescriptorFamilyAttribute })?;
                    family.downcast::<NSString>().ok()
                });
                let value = family.map(|family| {
                    PickedValue::Font(PickedFont { family_name: family.to_string(), size: self.ivars().size })
                });
                session.pick(value);
            }

            #[unsafe(method(fontPickerViewControllerDidCancel:))]
            fn did_cancel(&self, _controller: &UIFontPickerViewController) {
                if let Some(session) = self.ivars().session.upgrade() {
                    session.pick(None);
                }
            }
        }
    );

    /// The instance variables of the source of the item wheel.
    struct ItemSourceIvars {
        items: Vec<PlatformPickerItem>,
        /// The row the wheel stopped on last, an item that can be picked.
        selected: Cell<Option<usize>>,
    }

    impl ItemSourceIvars {
        fn enabled(&self) -> Vec<bool> {
            self.items.iter().map(|item| item.is_enabled).collect()
        }
    }

    define_class!(
        // SAFETY: as for the presentation delegate above.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "FerroItemPickerSource"]
        #[ivars = ItemSourceIvars]
        struct ItemSource;

        unsafe impl NSObjectProtocol for ItemSource {}

        unsafe impl UIPickerViewDataSource for ItemSource {
            #[unsafe(method(numberOfComponentsInPickerView:))]
            fn number_of_components(&self, _picker_view: &UIPickerView) -> NSInteger {
                1
            }

            #[unsafe(method(pickerView:numberOfRowsInComponent:))]
            fn number_of_rows(&self, _picker_view: &UIPickerView, _component: NSInteger) -> NSInteger {
                self.ivars().items.len() as NSInteger
            }
        }

        unsafe impl UIPickerViewDelegate for ItemSource {
            #[unsafe(method_id(pickerView:titleForRow:forComponent:))]
            fn title_for_row(
                &self,
                _picker_view: &UIPickerView,
                row: NSInteger,
                _component: NSInteger,
            ) -> Option<Retained<NSString>> {
                // The body of a method of define_class! returns its value through a conversion, so
                // `?` cannot leave it: the options are chained.
                usize::try_from(row)
                    .ok()
                    .and_then(|row| self.ivars().items.get(row))
                    .map(|item| NSString::from_str(&item.text))
            }

            #[unsafe(method(pickerView:didSelectRow:inComponent:))]
            fn did_select_row(&self, picker_view: &UIPickerView, row: NSInteger, component: NSInteger) {
                let Ok(row) = usize::try_from(row) else { return };
                let ivars = self.ivars();
                // An item that cannot be picked sends the wheel back.
                let settled = settle_row(&ivars.enabled(), row, ivars.selected.get());
                if let Some(settled) = settled {
                    ivars.selected.set(Some(settled));
                    if settled != row {
                        picker_view.selectRow_inComponent_animated(settled as NSInteger, component, true);
                    }
                }
            }
        }
    );

    macro_rules! new_object {
        ($type:ident, $mtm:expr, $ivars:expr) => {{
            let this = $mtm.alloc::<$type>().set_ivars($ivars);
            // SAFETY: `init` of `NSObject`, on the object that was just
            // allocated and whose instance variables are set.
            let this: Retained<$type> = unsafe { msg_send![super(this), init] };
            this
        }};
    }

    fn gmt() -> Retained<NSTimeZone> {
        NSTimeZone::timeZoneForSecondsFromGMT(0)
    }

    fn locale(identifier: &str) -> Retained<NSLocale> {
        NSLocale::localeWithLocaleIdentifier(&NSString::from_str(identifier))
    }

    /// The size a picker view asks for, or `fallback` while it has none.
    fn fitting_size(view: &UIView, fallback: CGSize) -> CGSize {
        let size = view.intrinsicContentSize();
        if size.width > 0.0 && size.height > 0.0 {
            size
        } else {
            fallback
        }
    }

    /// A view controller whose view is `view`, of the size `size`.
    fn container(mtm: MainThreadMarker, view: &UIView, size: CGSize) -> Retained<UIViewController> {
        let controller = UIViewController::new(mtm);
        controller.setView(Some(view));
        controller.setPreferredContentSize(size);
        controller
    }

    /// The pickers of a view.
    pub struct IosPlatformPicker {
        view: Weak<FerroView>,
        open: RefCell<Option<Rc<Session>>>,
    }

    impl IosPlatformPicker {
        /// The pickers of `view`; nothing is created before a picker opens.
        pub fn new(view: Weak<FerroView>) -> Rc<Self> {
            Rc::new(Self { view, open: RefCell::new(None) })
        }

        /// The controller to present from: the one on top of the root
        /// controller of the view's window.
        fn presenter(view: &FerroView) -> Option<Retained<UIViewController>> {
            let mut controller = view.window()?.rootViewController()?;
            while let Some(presented) = controller.presentedViewController() {
                if presented.isBeingDismissed() {
                    break;
                }
                controller = presented;
            }
            Some(controller)
        }

        /// Presents `controller` beside `anchor` for `session`; whether it is
        /// shown.
        fn present(
            &self,
            mtm: MainThreadMarker,
            controller: &Retained<UIViewController>,
            anchor: Rect,
            keep_popover: bool,
            session: &Rc<Session>,
        ) -> bool {
            // One picker at a time: the open one closes as dismissed.
            self.dismiss_open(false);
            let Some(view) = self.view.load() else { return false };
            let Some(presenter) = Self::presenter(&view) else { return false };

            controller.setModalPresentationStyle(UIModalPresentationStyle::Popover);
            let delegate =
                new_object!(PresentationDelegate, mtm, PresentationIvars { session: Rc::downgrade(session), keep_popover });
            if let Some(popover) = controller.popoverPresentationController() {
                popover.setSourceView(Some(&view));
                popover.setSourceRect(to_cg_rect(anchor));
                // SAFETY: the delegate implements the protocol; the popover
                // refers to it weakly, and the session keeps it.
                unsafe { popover.setDelegate(Some(ProtocolObject::from_ref(&*delegate))) };
            }
            session.keep(Retained::into_super(delegate));
            *session.controller.borrow_mut() = Some(controller.clone());
            *self.open.borrow_mut() = Some(session.clone());
            presenter.presentViewController_animated_completion(controller, true, None);
            true
        }

        fn dismiss_open(&self, animated: bool) {
            let open = self.open.borrow_mut().take();
            if let Some(session) = open {
                if session.is_open() {
                    session.dismiss_controller(animated);
                    session.finish(None);
                }
            }
        }
    }

    impl IPlatformPickerImpl for IosPlatformPicker {
        fn is_supported(&self, _kind: PlatformPickerKind) -> bool {
            // iOS 14, the minimum of the port, has all of them.
            true
        }

        fn is_default(&self, _kind: PlatformPickerKind) -> bool {
            true
        }

        fn pick_date(&self, request: DatePickRequest) -> bool {
            let Some(mtm) = MainThreadMarker::new() else { return false };
            let DatePickRequest {
                anchor, date, min_date, max_date, first_day_of_week, calendar_identifier: calendar_name, culture,
                completed,
            } = request;
            let kind = date.kind();
            let session = Session::new(Box::new(move |value| completed(value.and_then(PickedValue::into_date))));

            let picker = UIDatePicker::new(mtm);
            picker.setDatePickerMode(UIDatePickerMode::Date);
            picker.setPreferredDatePickerStyle(UIDatePickerStyle::Inline);
            picker.setLocale(Some(&locale(&locale_identifier(culture.name(), None))));
            let gmt = gmt();
            if let Some(calendar) = NSCalendar::calendarWithIdentifier(&NSString::from_str(calendar_identifier(&calendar_name))) {
                calendar.setTimeZone(&gmt);
                if let Some(day) = first_day_of_week {
                    calendar.setFirstWeekday(first_weekday(day));
                }
                picker.setCalendar(Some(&calendar));
            }
            picker.setTimeZone(Some(&gmt));
            if let Some(min_date) = min_date {
                picker.setMinimumDate(Some(&NSDate::dateWithTimeIntervalSince1970(date_to_seconds(min_date))));
            }
            if let Some(max_date) = max_date {
                picker.setMaximumDate(Some(&NSDate::dateWithTimeIntervalSince1970(date_to_seconds(max_date))));
            }
            picker.setDate(&NSDate::dateWithTimeIntervalSince1970(date_to_seconds(date)));
            picker.setBackgroundColor(Some(&UIColor::systemBackgroundColor()));

            // A tap on a day picks it.
            let weak = Rc::downgrade(&session);
            let on_change: Box<dyn Fn(&UIDatePicker)> = Box::new(move |picker: &UIDatePicker| {
                if let Some(session) = weak.upgrade() {
                    let picked = seconds_to_date(picker.date().timeIntervalSince1970(), kind);
                    session.pick(picked.map(PickedValue::Date));
                }
            });
            let target = new_object!(DatePickerTarget, mtm, DateChanged(on_change));
            // SAFETY: the target responds to the selector, which takes the
            // sender; a control does not retain its target, which the
            // session keeps.
            unsafe {
                picker.addTarget_action_forControlEvents(Some(&target), sel!(ferroDateChanged:), UIControlEvents::ValueChanged)
            };
            session.keep(Retained::into_super(target));

            let size = fitting_size(&picker, CGSize::new(320.0, 340.0));
            let controller = container(mtm, &picker, size);
            self.present(mtm, &controller, anchor, true, &session)
        }

        fn pick_time(&self, request: TimePickRequest) -> bool {
            let Some(mtm) = MainThreadMarker::new() else { return false };
            let TimePickRequest { anchor, time, is_24_hour_clock, minute_increment, culture, completed } = request;
            let session = Session::new(Box::new(move |value| completed(value.and_then(PickedValue::into_time))));

            let picker = UIDatePicker::new(mtm);
            picker.setDatePickerMode(UIDatePickerMode::Time);
            picker.setPreferredDatePickerStyle(UIDatePickerStyle::Wheels);
            picker.setLocale(Some(&locale(&locale_identifier(culture.name(), Some(is_24_hour_clock)))));
            picker.setTimeZone(Some(&gmt()));
            picker.setMinuteInterval(minute_interval(minute_increment));
            picker.setDate(&NSDate::dateWithTimeIntervalSince1970(time_to_seconds(time)));
            picker.setBackgroundColor(Some(&UIColor::systemBackgroundColor()));

            // The wheels apply their time when they close.
            let initial = seconds_to_time(time_to_seconds(time));
            let shown = picker.clone();
            *session.current.borrow_mut() = Some(Box::new(move || {
                let time = seconds_to_time(shown.date().timeIntervalSince1970());
                (time != initial).then_some(PickedValue::Time(time))
            }));

            let size = fitting_size(&picker, CGSize::new(280.0, 216.0));
            let controller = container(mtm, &picker, size);
            self.present(mtm, &controller, anchor, true, &session)
        }

        fn pick_color(&self, request: ColorPickRequest) -> bool {
            let Some(mtm) = MainThreadMarker::new() else { return false };
            let ColorPickRequest { anchor, color, is_alpha_enabled, completed } = request;
            let session = Session::new(Box::new(move |value| completed(value.and_then(PickedValue::into_color))));

            let picker = UIColorPickerViewController::new(mtm);
            let [red, green, blue, alpha] = color_to_components(color);
            picker.setSelectedColor(&UIColor::colorWithRed_green_blue_alpha(red, green, blue, alpha));
            picker.setSupportsAlpha(is_alpha_enabled);
            let delegate = new_object!(ColorPickerDelegate, mtm, SessionRef(Rc::downgrade(&session)));
            picker.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
            session.keep(Retained::into_super(delegate));

            // The color picker applies its color when it closes.
            let shown = picker.clone();
            *session.current.borrow_mut() = Some(Box::new(move || {
                let selected = shown.selectedColor();
                let mut components: [CGFloat; 4] = [0.0; 4];
                let [red, green, blue, alpha] = &mut components;
                // SAFETY: the four pointers are to variables of this
                // closure, which live for the call.
                let converted = unsafe { selected.getRed_green_blue_alpha(red, green, blue, alpha) };
                let picked = components_to_color(components);
                (converted && picked != color).then_some(PickedValue::Color(picked))
            }));

            let controller: Retained<UIViewController> = Retained::into_super(picker);
            self.present(mtm, &controller, anchor, false, &session)
        }

        fn pick_font(&self, request: FontPickRequest) -> bool {
            let Some(mtm) = MainThreadMarker::new() else { return false };
            let FontPickRequest { anchor, family_name, size, completed } = request;
            let session = Session::new(Box::new(move |value| completed(value.and_then(PickedValue::into_font))));

            let configuration = UIFontPickerViewControllerConfiguration::new(mtm);
            let picker = UIFontPickerViewController::initWithConfiguration(mtm.alloc(), &configuration);
            if let Some(family_name) = family_name.filter(|name| !name.is_empty()) {
                let family = NSString::from_str(&family_name);
                let value: &AnyObject = &family;
                // SAFETY: the key is a constant of UIKit, and the value of
                // the family attribute is a string.
                let descriptor = unsafe {
                    let attributes =
                        NSDictionary::<NSString, AnyObject>::from_slices(&[UIFontDescriptorFamilyAttribute], &[value]);
                    UIFontDescriptor::fontDescriptorWithFontAttributes(&attributes)
                };
                picker.setSelectedFontDescriptor(Some(&descriptor));
            }
            let delegate =
                new_object!(FontPickerDelegate, mtm, FontPickerIvars { session: Rc::downgrade(&session), size });
            picker.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
            session.keep(Retained::into_super(delegate));

            let controller: Retained<UIViewController> = Retained::into_super(picker);
            controller.setPreferredContentSize(CGSize::new(375.0, 480.0));
            self.present(mtm, &controller, anchor, false, &session)
        }

        fn pick_item(&self, request: ItemPickRequest) -> bool {
            let Some(mtm) = MainThreadMarker::new() else { return false };
            let ItemPickRequest { anchor, title: _, items, selected_index, completed } = request;
            if items.is_empty() {
                return false;
            }
            let session = Session::new(Box::new(move |value| completed(value.and_then(PickedValue::into_item))));

            let enabled: Vec<bool> = items.iter().map(|item| item.is_enabled).collect();
            let row = initial_row(&enabled, selected_index);
            let initial = selected_index;
            let source = new_object!(ItemSource, mtm, ItemSourceIvars { items, selected: Cell::new(Some(row)) });
            let picker = UIPickerView::new(mtm);
            picker.setDataSource(Some(ProtocolObject::from_ref(&*source)));
            picker.setDelegate(Some(ProtocolObject::from_ref(&*source)));
            picker.selectRow_inComponent_animated(row as NSInteger, 0, false);
            picker.setBackgroundColor(Some(&UIColor::systemBackgroundColor()));
            session.keep(Retained::into_super(source.clone()));

            // The wheel applies its item when it closes.
            let shown = source.clone();
            *session.current.borrow_mut() = Some(Box::new(move || {
                let selected = shown.ivars().selected.get();
                selected.filter(|selected| Some(*selected) != initial).map(PickedValue::Item)
            }));

            let controller = container(mtm, &picker, CGSize::new(320.0, 216.0));
            self.present(mtm, &controller, anchor, true, &session)
        }

        fn dismiss(&self) {
            self.dismiss_open(true);
        }

        fn is_open(&self) -> bool {
            self.open.borrow().as_ref().is_some_and(|session| session.is_open())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_date_is_midnight_gmt_of_its_day() {
        let date = DateTime::new(2026, 12, 7);
        let seconds = date_to_seconds(date);
        assert_eq!(1_796_601_600.0, seconds);
        assert_eq!(Some(date), seconds_to_date(seconds, date.kind()));
        // Any time of the day is that day.
        assert_eq!(Some(date), seconds_to_date(seconds + 86_399.0, date.kind()));
        // The time of day of the date shown first is left out.
        assert_eq!(seconds, date_to_seconds(DateTime::new_with_time(2026, 12, 7, 18, 30, 0)));
        // Before 1970 too.
        let old = DateTime::new(1969, 7, 20);
        assert_eq!(Some(old), seconds_to_date(date_to_seconds(old) + 3600.0, old.kind()));
        assert_eq!(None, seconds_to_date(f64::NAN, DateTimeKind::Unspecified));
    }

    #[test]
    fn a_time_of_day_is_whole_minutes_past_the_reference_day() {
        let time = SignedDuration::from_hms(13, 45, 0);
        let seconds = time_to_seconds(time);
        assert_eq!(978_307_200.0 + 13.0 * 3600.0 + 45.0 * 60.0, seconds);
        assert_eq!(time, seconds_to_time(seconds));
        // Seconds are rounded to the minute; a time past a day wraps.
        assert_eq!(SignedDuration::from_hms(13, 46, 0), seconds_to_time(time_to_seconds(SignedDuration::from_hms(13, 45, 40))));
        assert_eq!(SignedDuration::from_hms(1, 0, 0), seconds_to_time(time_to_seconds(SignedDuration::from_hms(25, 0, 0))));
        assert_eq!(SignedDuration::from_hms(23, 0, 0), seconds_to_time(time_to_seconds(SignedDuration::from_hms(-1, 0, 0))));
    }

    #[test]
    fn the_minute_interval_divides_an_hour() {
        assert_eq!(1, minute_interval(0));
        assert_eq!(1, minute_interval(1));
        assert_eq!(5, minute_interval(5));
        assert_eq!(6, minute_interval(7));
        assert_eq!(15, minute_interval(15));
        assert_eq!(20, minute_interval(25));
        assert_eq!(30, minute_interval(59));
    }

    #[test]
    fn calendars_locales_and_weekdays_are_those_of_foundation() {
        assert_eq!("gregorian", calendar_identifier("GregorianCalendar"));
        assert_eq!("japanese", calendar_identifier("JapaneseCalendar"));
        assert_eq!("buddhist", calendar_identifier("ThaiCalendar"));
        assert_eq!("gregorian", calendar_identifier("JulianCalendar"));
        assert_eq!("en_US", locale_identifier("en-US", None));
        assert_eq!("pl_PL@hours=h23", locale_identifier("pl-PL", Some(true)));
        assert_eq!("en_GB@hours=h12", locale_identifier("en-GB", Some(false)));
        assert_eq!("en_US_POSIX", locale_identifier("", None));
        assert_eq!(1, first_weekday(DayOfWeek::Sunday));
        assert_eq!(2, first_weekday(DayOfWeek::Monday));
        assert_eq!(7, first_weekday(DayOfWeek::Saturday));
    }

    #[test]
    fn colors_round_trip_through_their_components() {
        let color = Color::from_argb(128, 255, 64, 0);
        assert_eq!(color, components_to_color(color_to_components(color)));
        // Extended sRGB components are clamped.
        assert_eq!(Color::from_argb(255, 255, 0, 0), components_to_color([1.2, -0.1, 0.0, 1.0]));
    }

    #[test]
    fn the_item_wheel_starts_on_the_selection_and_skips_items_that_cannot_be_picked() {
        let enabled = [false, true, false, true, true];
        assert_eq!(3, initial_row(&enabled, Some(3)));
        assert_eq!(1, initial_row(&enabled, None));
        assert_eq!(1, initial_row(&enabled, Some(9)));
        assert_eq!(0, initial_row(&[false, false], None));

        assert_eq!(Some(4), settle_row(&enabled, 4, Some(1)));
        // Back to the last item that could be picked...
        assert_eq!(Some(3), settle_row(&enabled, 2, Some(3)));
        // ...or to the nearest one.
        assert_eq!(Some(1), settle_row(&enabled, 0, None));
        assert_eq!(Some(1), settle_row(&enabled, 2, None));
        assert_eq!(None, settle_row(&[false, false], 0, None));
    }

    #[test]
    fn a_picked_value_is_of_its_kind_only() {
        assert_eq!(Some(3), PickedValue::Item(3).into_item());
        assert_eq!(None, PickedValue::Item(3).into_date());
        let font = PickedFont { family_name: "Avenir".to_string(), size: Some(14.0) };
        assert_eq!(Some(font.clone()), PickedValue::Font(font).into_font());
    }
}
