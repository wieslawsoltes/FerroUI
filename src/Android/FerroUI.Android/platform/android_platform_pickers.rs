//! The pickers of Android for the picker controls (#1853, docs/porting/native-os-integration.md,
//! section 3.7): `DatePickerDialog` for `DatePicker` and `CalendarDatePicker`, `TimePickerDialog`
//! for `TimePicker`, and a `ListPopupWindow` anchored to a transparent view over the control for
//! `ComboBox` and a menu of radio items, as a `Spinner` shows its list
//! (`org.ferroui.android.FerroPickers`). The dialogs and the popup follow the light or dark theme
//! of the application. FerroUI keeps drawing the controls; created on first use.

use ferroui_platform_core::utilities::SignedDuration;
use ferroui_windowing_contracts::platform::{
    DatePickRequest, IPlatformPickerImpl, ItemPickRequest, PlatformPickerKind, TimePickRequest,
};
use ferroui_platform_core::utilities::DateTime;
use ferroui_geometry::Rect;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// The calendar the date dialog of Android shows.
const GREGORIAN_CALENDAR: &str = "GregorianCalendar";

/// What the Java side reports (`FerroPickers.RESULT_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PickerResult {
    Dismissed,
    /// Year, month (1 to 12), day.
    Date(i32, i32, i32),
    /// Minutes since midnight.
    Time(i32),
    Item(i32),
}

impl PickerResult {
    /// Reads the kind, the number and the value of a `NativeCallback.invoke` of `FerroPickers`.
    pub(crate) fn from_callback(kind: i32, number: i64, value: i32) -> Option<PickerResult> {
        match kind {
            0 => Some(Self::Dismissed),
            1 => {
                let year = (number / 10000) as i32;
                let month = ((number / 100) % 100) as i32;
                let day = (number % 100) as i32;
                Some(Self::Date(year, month, day))
            }
            2 => Some(Self::Time(value)),
            3 => Some(Self::Item(value)),
            _ => None,
        }
    }
}

/// A date as the Java side takes it: year, month (1 to 12), day.
pub(crate) type JavaDate = (i32, i32, i32);

/// The date dialog to show.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DateDialog {
    pub date: JavaDate,
    pub min: Option<JavaDate>,
    pub max: Option<JavaDate>,
    /// A `Calendar` day (1 for Sunday to 7 for Saturday); `None` for the locale's.
    pub first_day_of_week: Option<i32>,
    pub dark: bool,
}

/// The time dialog to show.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TimeDialog {
    pub hour: i32,
    pub minute: i32,
    pub is_24_hour: bool,
    pub dark: bool,
}

/// The list of items to show below a control.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ItemPopup {
    /// The control, in device-independent pixels of the view.
    pub anchor: Rect,
    pub texts: Vec<String>,
    /// A '1' for each item that can be picked, a '0' for the others.
    pub enabled: String,
    pub selected: Option<usize>,
    pub dark: bool,
}

/// The receiver of the result of a shown picker.
pub(crate) type ResultHandler = Rc<dyn Fn(PickerResult)>;

/// What the pickers ask of the Java side; `false` when it cannot show the picker (no window).
pub(crate) trait IPickerHost {
    fn show_date(&self, dialog: &DateDialog, on_result: ResultHandler) -> bool;
    fn show_time(&self, dialog: &TimeDialog, on_result: ResultHandler) -> bool;
    fn show_items(&self, popup: &ItemPopup, on_result: ResultHandler) -> bool;
    /// Closes the open picker. Its result is no longer read.
    fn dismiss(&self);
}

/// The request of the open picker, which takes the result.
enum Pending {
    Date(Box<dyn FnOnce(Option<DateTime>)>),
    Time { completed: Box<dyn FnOnce(Option<SignedDuration>)>, minute_increment: u8 },
    Item { completed: Box<dyn FnOnce(Option<usize>)>, enabled: Vec<bool> },
}

impl Pending {
    /// Completes the request with `result`; a result of another kind completes it as dismissed.
    fn complete(self, result: PickerResult) {
        match self {
            Pending::Date(completed) => completed(match result {
                PickerResult::Date(year, month, day) => DateTime::try_new(year, month, day),
                _ => None,
            }),
            Pending::Time { completed, minute_increment } => completed(match result {
                PickerResult::Time(minutes) => picked_time(minutes, minute_increment),
                _ => None,
            }),
            Pending::Item { completed, enabled } => completed(match result {
                PickerResult::Item(index) => usize::try_from(index)
                    .ok()
                    .filter(|index| enabled.get(*index).copied().unwrap_or(false)),
                _ => None,
            }),
        }
    }
}

/// The time of day a picked number of minutes stands for: the minutes are snapped down to the
/// increment of the control, since the time dialog of Android shows every minute.
pub(crate) fn picked_time(minutes: i32, minute_increment: u8) -> Option<SignedDuration> {
    if !(0..24 * 60).contains(&minutes) {
        return None;
    }
    let increment = i32::from(minute_increment.clamp(1, 59));
    let (hour, minute) = (minutes / 60, minutes % 60);
    Some(SignedDuration::from_hms(hour, minute - minute % increment, 0))
}

/// The pickers of an Android top level.
pub(crate) struct AndroidPlatformPickers {
    host: Box<dyn IPickerHost>,
    /// Whether the application shows a dark theme now.
    is_dark: Box<dyn Fn() -> bool>,
    pending: RefCell<Option<Pending>>,
    /// The number of the shown picker: a result of an earlier one is not read.
    generation: Cell<u64>,
    this: Weak<AndroidPlatformPickers>,
}

impl AndroidPlatformPickers {
    pub(crate) fn new(host: Box<dyn IPickerHost>, is_dark: Box<dyn Fn() -> bool>) -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            host,
            is_dark,
            pending: RefCell::new(None),
            generation: Cell::new(0),
            this: this.clone(),
        })
    }

    /// Closes the open picker as dismissed, then numbers the next one and makes its receiver.
    fn begin(&self) -> (u64, ResultHandler) {
        self.dismiss();
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        let this = self.this.clone();
        let handler: ResultHandler = Rc::new(move |result| {
            if let Some(this) = this.upgrade() {
                this.finish(generation, result);
            }
        });
        (generation, handler)
    }

    /// The result of the picker numbered `generation`.
    pub(crate) fn finish(&self, generation: u64, result: PickerResult) {
        if generation != self.generation.get() {
            return;
        }
        let pending = self.pending.borrow_mut().take();
        if let Some(pending) = pending {
            pending.complete(result);
        }
    }

    fn show(&self, pending: Pending, show: impl FnOnce(ResultHandler) -> bool) -> bool {
        let (_, handler) = self.begin();
        // Pending before the call: a host that reports at once finds it.
        *self.pending.borrow_mut() = Some(pending);
        if show(handler) {
            true
        } else {
            // Not shown: the request is dropped without its `completed`.
            self.generation.set(self.generation.get() + 1);
            drop(self.pending.borrow_mut().take());
            false
        }
    }
}

/// The date of `date` for the Java side.
fn java_date(date: DateTime) -> JavaDate {
    (date.year(), date.month(), date.day())
}

/// The date dialog of a request; `None` for a calendar the dialog does not show.
pub(crate) fn date_dialog(request: &DatePickRequest, dark: bool) -> Option<DateDialog> {
    if request.calendar_identifier != GREGORIAN_CALENDAR {
        return None;
    }
    let (min, max) = match (request.min_date, request.max_date) {
        // An empty range has no picker of its own: the dialog shows the minimum only.
        (Some(min), Some(max)) if min > max => (Some(min), Some(min)),
        range => range,
    };
    let mut date = request.date;
    if let Some(min) = min {
        date = date.max(min);
    }
    if let Some(max) = max {
        date = date.min(max);
    }
    Some(DateDialog {
        date: java_date(date),
        min: min.map(java_date),
        max: max.map(java_date),
        first_day_of_week: request.first_day_of_week.map(|day| day as i32 + 1),
        dark,
    })
}

/// The time dialog of a request.
pub(crate) fn time_dialog(request: &TimePickRequest, dark: bool) -> TimeDialog {
    let minutes = (request.time.total_minutes().floor() as i64).rem_euclid(24 * 60) as i32;
    TimeDialog { hour: minutes / 60, minute: minutes % 60, is_24_hour: request.is_24_hour_clock, dark }
}

/// The item popup of a request; `None` without items.
pub(crate) fn item_popup(request: &ItemPickRequest, dark: bool) -> Option<ItemPopup> {
    if request.items.is_empty() {
        return None;
    }
    Some(ItemPopup {
        anchor: request.anchor,
        texts: request.items.iter().map(|item| item.text.clone()).collect(),
        enabled: request.items.iter().map(|item| if item.is_enabled { '1' } else { '0' }).collect(),
        selected: request.selected_index.filter(|index| *index < request.items.len()),
        dark,
    })
}

impl IPlatformPickerImpl for AndroidPlatformPickers {
    fn is_supported(&self, kind: PlatformPickerKind) -> bool {
        matches!(kind, PlatformPickerKind::Date | PlatformPickerKind::Time | PlatformPickerKind::Item)
    }

    /// Users of Android expect its dialogs and its drop-down list.
    fn is_default(&self, kind: PlatformPickerKind) -> bool {
        self.is_supported(kind)
    }

    fn pick_date(&self, request: DatePickRequest) -> bool {
        let Some(dialog) = date_dialog(&request, (self.is_dark)()) else {
            return false;
        };
        self.show(Pending::Date(request.completed), |handler| self.host.show_date(&dialog, handler))
    }

    fn pick_time(&self, request: TimePickRequest) -> bool {
        let dialog = time_dialog(&request, (self.is_dark)());
        let pending = Pending::Time { completed: request.completed, minute_increment: request.minute_increment };
        self.show(pending, |handler| self.host.show_time(&dialog, handler))
    }

    fn pick_item(&self, request: ItemPickRequest) -> bool {
        let Some(popup) = item_popup(&request, (self.is_dark)()) else {
            return false;
        };
        let enabled = request.items.iter().map(|item| item.is_enabled).collect();
        self.show(Pending::Item { completed: request.completed, enabled }, |handler| {
            self.host.show_items(&popup, handler)
        })
    }

    fn dismiss(&self) {
        let pending = self.pending.borrow_mut().take();
        if let Some(pending) = pending {
            self.generation.set(self.generation.get() + 1);
            self.host.dismiss();
            pending.complete(PickerResult::Dismissed);
        }
    }

    fn is_open(&self) -> bool {
        self.pending.borrow().is_some()
    }
}

#[cfg(target_os = "android")]
pub(crate) use imp::ViewPickerHost;

#[cfg(target_os = "android")]
mod imp {
    use super::{DateDialog, IPickerHost, ItemPopup, PickerResult, ResultHandler, TimeDialog};
    use crate::interop::java::{
        call_static_boolean, call_static_void, new_string_array, JavaClass, JavaObject, JavaValue,
    };
    use crate::interop::java_callback::JavaCallback;
    use std::cell::RefCell;

    const FERRO_PICKERS: &str = "org/ferroui/android/FerroPickers";

    /// The pickers of the Java layer for a `FerroView`.
    pub(crate) struct ViewPickerHost {
        view: JavaObject,
        /// The callback of the shown picker, kept until the next one.
        callback: RefCell<Option<JavaCallback>>,
    }

    impl ViewPickerHost {
        pub(crate) fn new(view: JavaObject) -> Self {
            Self { view, callback: RefCell::new(None) }
        }

        /// A callback that reads the results of `FerroPickers` into `on_result`.
        fn callback(&self, on_result: ResultHandler) -> i64 {
            let callback = JavaCallback::new(move |args| {
                if let Some(result) = PickerResult::from_callback(args.kind, args.number, args.value) {
                    on_result(result);
                }
                true
            });
            let handle = callback.handle();
            // The previous callback is dropped after the borrow ends.
            let previous = self.callback.borrow_mut().replace(callback);
            drop(previous);
            handle
        }
    }

    fn bound(date: Option<(i32, i32, i32)>) -> (i32, i32, i32) {
        date.unwrap_or((0, 0, 0))
    }

    impl IPickerHost for ViewPickerHost {
        fn show_date(&self, dialog: &DateDialog, on_result: ResultHandler) -> bool {
            let callback = self.callback(on_result);
            let (min, max) = (bound(dialog.min), bound(dialog.max));
            call_static_boolean(
                &JavaClass::find(FERRO_PICKERS),
                "showDatePicker",
                "(Landroid/view/View;JIIIIIIIIIIZ)Z",
                &[
                    JavaValue::Object(Some(&self.view)),
                    JavaValue::Long(callback),
                    JavaValue::Int(dialog.date.0),
                    JavaValue::Int(dialog.date.1),
                    JavaValue::Int(dialog.date.2),
                    JavaValue::Int(min.0),
                    JavaValue::Int(min.1),
                    JavaValue::Int(min.2),
                    JavaValue::Int(max.0),
                    JavaValue::Int(max.1),
                    JavaValue::Int(max.2),
                    JavaValue::Int(dialog.first_day_of_week.unwrap_or(0)),
                    JavaValue::Boolean(dialog.dark),
                ],
            )
        }

        fn show_time(&self, dialog: &TimeDialog, on_result: ResultHandler) -> bool {
            let callback = self.callback(on_result);
            call_static_boolean(
                &JavaClass::find(FERRO_PICKERS),
                "showTimePicker",
                "(Landroid/view/View;JIIZZ)Z",
                &[
                    JavaValue::Object(Some(&self.view)),
                    JavaValue::Long(callback),
                    JavaValue::Int(dialog.hour),
                    JavaValue::Int(dialog.minute),
                    JavaValue::Boolean(dialog.is_24_hour),
                    JavaValue::Boolean(dialog.dark),
                ],
            )
        }

        fn show_items(&self, popup: &ItemPopup, on_result: ResultHandler) -> bool {
            let callback = self.callback(on_result);
            let texts = new_string_array(&popup.texts);
            call_static_boolean(
                &JavaClass::find(FERRO_PICKERS),
                "showItemPicker",
                "(Landroid/view/View;JFFFF[Ljava/lang/String;Ljava/lang/String;IZ)Z",
                &[
                    JavaValue::Object(Some(&self.view)),
                    JavaValue::Long(callback),
                    JavaValue::Float(popup.anchor.x as f32),
                    JavaValue::Float(popup.anchor.y as f32),
                    JavaValue::Float(popup.anchor.right() as f32),
                    JavaValue::Float(popup.anchor.bottom() as f32),
                    JavaValue::Object(Some(&texts)),
                    JavaValue::String(&popup.enabled),
                    JavaValue::Int(popup.selected.map_or(-1, |index| index as i32)),
                    JavaValue::Boolean(popup.dark),
                ],
            )
        }

        fn dismiss(&self) {
            call_static_void(&JavaClass::find(FERRO_PICKERS), "dismiss", "()V", &[]);
        }
    }
}

#[cfg(test)]
mod tests {
    // Not from the reference, which has no pickers of the platform.
    use super::*;
    use ferroui_windowing_contracts::platform::PlatformPickerItem;
    use ferroui_platform_core::utilities::{CultureInfo, DayOfWeek};

    #[derive(Default)]
    struct HostState {
        calls: RefCell<Vec<String>>,
        handler: RefCell<Option<ResultHandler>>,
        refuse: Cell<bool>,
        last_date: RefCell<Option<DateDialog>>,
        last_time: RefCell<Option<TimeDialog>>,
        last_items: RefCell<Option<ItemPopup>>,
    }

    struct Host(Rc<HostState>);

    impl IPickerHost for Host {
        fn show_date(&self, dialog: &DateDialog, on_result: ResultHandler) -> bool {
            self.0.calls.borrow_mut().push("date".into());
            *self.0.last_date.borrow_mut() = Some(dialog.clone());
            *self.0.handler.borrow_mut() = Some(on_result);
            !self.0.refuse.get()
        }
        fn show_time(&self, dialog: &TimeDialog, on_result: ResultHandler) -> bool {
            self.0.calls.borrow_mut().push("time".into());
            *self.0.last_time.borrow_mut() = Some(dialog.clone());
            *self.0.handler.borrow_mut() = Some(on_result);
            !self.0.refuse.get()
        }
        fn show_items(&self, popup: &ItemPopup, on_result: ResultHandler) -> bool {
            self.0.calls.borrow_mut().push("items".into());
            *self.0.last_items.borrow_mut() = Some(popup.clone());
            *self.0.handler.borrow_mut() = Some(on_result);
            !self.0.refuse.get()
        }
        fn dismiss(&self) {
            self.0.calls.borrow_mut().push("dismiss".into());
        }
    }

    impl HostState {
        /// The Java side reports a result of the picker it showed last.
        fn report(&self, result: PickerResult) {
            let handler = self.handler.borrow().clone().expect("a picker was shown");
            handler(result);
        }
    }

    fn pickers(dark: bool) -> (Rc<AndroidPlatformPickers>, Rc<HostState>) {
        let state = Rc::new(HostState::default());
        let pickers = AndroidPlatformPickers::new(Box::new(Host(state.clone())), Box::new(move || dark));
        (pickers, state)
    }

    fn date_request(completed: impl FnOnce(Option<DateTime>) + 'static) -> DatePickRequest {
        DatePickRequest {
            anchor: Rect::new(10.0, 20.0, 200.0, 40.0),
            date: DateTime::new(2026, 12, 7),
            min_date: Some(DateTime::new(2026, 1, 1)),
            max_date: Some(DateTime::new(2027, 12, 31)),
            first_day_of_week: Some(DayOfWeek::Monday),
            calendar_identifier: GREGORIAN_CALENDAR.to_string(),
            culture: CultureInfo::invariant_culture(),
            completed: Box::new(completed),
        }
    }

    fn time_request(
        time: SignedDuration,
        increment: u8,
        completed: impl FnOnce(Option<SignedDuration>) + 'static,
    ) -> TimePickRequest {
        TimePickRequest {
            anchor: Rect::new(0.0, 0.0, 100.0, 32.0),
            time,
            is_24_hour_clock: false,
            minute_increment: increment,
            culture: CultureInfo::invariant_culture(),
            completed: Box::new(completed),
        }
    }

    fn item_request(completed: impl FnOnce(Option<usize>) + 'static) -> ItemPickRequest {
        let item = |text: &str, is_enabled| PlatformPickerItem { text: text.to_string(), is_enabled };
        ItemPickRequest {
            anchor: Rect::new(16.0, 100.0, 240.0, 32.0),
            title: Some("Fruit".to_string()),
            items: vec![item("Apple", true), item("Banana", false), item("Cherry", true)],
            selected_index: Some(2),
            completed: Box::new(completed),
        }
    }

    fn slot<T: 'static>() -> (Rc<RefCell<Vec<T>>>, impl FnOnce(T) + 'static) {
        let values = Rc::new(RefCell::new(Vec::new()));
        let sink = values.clone();
        (values, move |value| sink.borrow_mut().push(value))
    }

    #[test]
    fn android_has_date_time_and_item_pickers_by_default() {
        let (pickers, _) = pickers(false);
        for kind in [PlatformPickerKind::Date, PlatformPickerKind::Time, PlatformPickerKind::Item] {
            assert!(pickers.is_supported(kind) && pickers.is_default(kind), "{kind:?}");
        }
        for kind in [PlatformPickerKind::Color, PlatformPickerKind::Font] {
            assert!(!pickers.is_supported(kind) && !pickers.is_default(kind), "{kind:?}");
        }
    }

    #[test]
    fn the_date_dialog_shows_the_date_the_range_and_the_first_day_of_the_week() {
        let (pickers, state) = pickers(true);
        let (picked, completed) = slot();
        assert!(pickers.pick_date(date_request(completed)));
        assert!(pickers.is_open());
        assert_eq!(
            *state.last_date.borrow(),
            Some(DateDialog {
                date: (2026, 12, 7),
                min: Some((2026, 1, 1)),
                max: Some((2027, 12, 31)),
                first_day_of_week: Some(2),
                dark: true,
            })
        );

        state.report(PickerResult::Date(2027, 2, 14));
        assert_eq!(*picked.borrow(), [Some(DateTime::new(2027, 2, 14))]);
        assert!(!pickers.is_open());

        // The dismissal the dialog reports after the date is not read twice.
        state.report(PickerResult::Dismissed);
        assert_eq!(picked.borrow().len(), 1);
    }

    #[test]
    fn a_date_outside_the_range_opens_at_the_nearest_end_and_other_calendars_stay_drawn() {
        let mut request = date_request(|_| {});
        request.date = DateTime::new(2020, 5, 5);
        assert_eq!(date_dialog(&request, false).unwrap().date, (2026, 1, 1));
        request.date = DateTime::new(2030, 5, 5);
        assert_eq!(date_dialog(&request, false).unwrap().date, (2027, 12, 31));
        request.first_day_of_week = None;
        request.min_date = None;
        assert_eq!(date_dialog(&request, false).unwrap().first_day_of_week, None);
        assert_eq!(date_dialog(&request, false).unwrap().min, None);

        request.calendar_identifier = "HebrewCalendar".to_string();
        assert_eq!(date_dialog(&request, false), None);
        let (pickers, state) = pickers(false);
        let mut request = date_request(|_| panic!("a refused request does not complete"));
        request.calendar_identifier = "JapaneseCalendar".to_string();
        assert!(!pickers.pick_date(request));
        assert!(state.calls.borrow().is_empty());
    }

    #[test]
    fn the_time_dialog_has_the_clock_of_the_control_and_the_minutes_snap_to_the_increment() {
        let (pickers, state) = pickers(false);
        let (picked, completed) = slot();
        assert!(pickers.pick_time(time_request(SignedDuration::from_hms(14, 37, 0), 15, completed)));
        assert_eq!(
            *state.last_time.borrow(),
            Some(TimeDialog { hour: 14, minute: 37, is_24_hour: false, dark: false })
        );

        state.report(PickerResult::Time(9 * 60 + 52));
        assert_eq!(*picked.borrow(), [Some(SignedDuration::from_hms(9, 45, 0))]);

        assert_eq!(picked_time(0, 1), Some(SignedDuration::from_hms(0, 0, 0)));
        assert_eq!(picked_time(23 * 60 + 59, 1), Some(SignedDuration::from_hms(23, 59, 0)));
        assert_eq!(picked_time(23 * 60 + 59, 0), Some(SignedDuration::from_hms(23, 59, 0)));
        assert_eq!(picked_time(24 * 60, 1), None);
        assert_eq!(picked_time(-1, 1), None);
    }

    #[test]
    fn the_list_shows_the_items_below_the_control_and_a_disabled_item_is_no_pick() {
        let (pickers, state) = pickers(true);
        let (picked, completed) = slot();
        assert!(pickers.pick_item(item_request(completed)));
        assert_eq!(
            *state.last_items.borrow(),
            Some(ItemPopup {
                anchor: Rect::new(16.0, 100.0, 240.0, 32.0),
                texts: vec!["Apple".to_string(), "Banana".to_string(), "Cherry".to_string()],
                enabled: "101".to_string(),
                selected: Some(2),
                dark: true,
            })
        );
        state.report(PickerResult::Item(0));
        assert_eq!(*picked.borrow(), [Some(0)]);

        let (picked, completed) = slot();
        assert!(pickers.pick_item(item_request(completed)));
        state.report(PickerResult::Item(1));
        state.report(PickerResult::Item(9));
        assert_eq!(*picked.borrow(), [None]);

        let mut empty = item_request(|_| panic!("an empty list does not complete"));
        empty.items.clear();
        assert!(!pickers.pick_item(empty));
    }

    #[test]
    fn dismissing_completes_with_nothing_once_and_a_new_picker_closes_the_open_one() {
        let (pickers, state) = pickers(false);
        let (first, completed) = slot();
        assert!(pickers.pick_date(date_request(completed)));
        let first_handler = state.handler.borrow().clone().unwrap();

        let (second, completed) = slot();
        assert!(pickers.pick_time(time_request(SignedDuration::from_hms(8, 0, 0), 1, completed)));
        assert_eq!(*first.borrow(), [None]);
        assert_eq!(*state.calls.borrow(), ["date", "dismiss", "time"]);

        // A late result of the first picker reaches nothing.
        first_handler(PickerResult::Date(2026, 1, 2));
        assert_eq!(first.borrow().len(), 1);
        assert!(second.borrow().is_empty());

        pickers.dismiss();
        assert_eq!(*second.borrow(), [None]);
        assert!(!pickers.is_open());
        // Nothing open: nothing to close.
        pickers.dismiss();
        assert_eq!(state.calls.borrow().iter().filter(|call| *call == "dismiss").count(), 2);
    }

    #[test]
    fn a_picker_the_view_cannot_show_drops_the_request() {
        let (pickers, state) = pickers(false);
        state.refuse.set(true);
        assert!(!pickers.pick_date(date_request(|_| panic!("a dropped request does not complete"))));
        assert!(!pickers.is_open());
        state.report(PickerResult::Dismissed);
    }

    #[test]
    fn the_results_of_the_java_side_are_read() {
        assert_eq!(PickerResult::from_callback(0, 0, 0), Some(PickerResult::Dismissed));
        assert_eq!(PickerResult::from_callback(1, 20_270_214, 0), Some(PickerResult::Date(2027, 2, 14)));
        assert_eq!(PickerResult::from_callback(2, 0, 605), Some(PickerResult::Time(605)));
        assert_eq!(PickerResult::from_callback(3, 0, 4), Some(PickerResult::Item(4)));
        assert_eq!(PickerResult::from_callback(9, 0, 0), None);
    }

    #[test]
    fn the_time_of_the_request_is_a_time_of_day() {
        let request = time_request(SignedDuration::from_hms(25, 10, 0), 1, |_| {});
        let expected = TimeDialog { hour: 1, minute: 10, is_24_hour: false, dark: true };
        assert_eq!(time_dialog(&request, true), expected);
    }
}
