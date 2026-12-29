//! The pickers of the platform: the date and time dialogs and the popup menu of Android, the date
//! picker, the color and font pickers and the pop-up menus of iOS, the color and font panels of
//! macOS, the input element pickers of a browser (docs/porting/native-os-integration.md, #1852).
//! An optional feature of the platform implementation of a top level; a platform without it keeps
//! the drawn flyouts of the picker controls.

use ferroui_platform_core::utilities::SignedDuration;
use ferroui_rendering_contracts::media::Color;
use ferroui_platform_core::utilities::{CultureInfo, DateTime, DayOfWeek};
use ferroui_geometry::Rect;

/// The kinds of picker a platform can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlatformPickerKind {
    /// A date: `DatePicker`, `CalendarDatePicker`.
    Date,
    /// A time of day: `TimePicker`.
    Time,
    /// A color: `ColorPicker`, a `ColorView` in a flyout.
    Color,
    /// A font family and size.
    Font,
    /// One item of a list: `ComboBox`, a `DropDownButton` with a menu of radio items.
    Item,
}

/// What a control asks the date picker of the platform to show.
pub struct DatePickRequest {
    /// The control, in device-independent pixels of the top level: the picker opens beside it.
    pub anchor: Rect,
    /// The date shown first (its time of day is ignored).
    pub date: DateTime,
    /// The first date that can be picked.
    pub min_date: Option<DateTime>,
    /// The last date that can be picked.
    pub max_date: Option<DateTime>,
    /// The first day of a week in a calendar view; `None` for the culture's.
    pub first_day_of_week: Option<DayOfWeek>,
    /// The calendar system (a `Windows.Globalization.CalendarIdentifiers` value, as
    /// `"GregorianCalendar"`).
    pub calendar_identifier: String,
    /// The culture of the names and the order of the parts of a date.
    pub culture: CultureInfo,
    /// Gets the picked date (midnight of the day), or `None` when the picker was dismissed; on the
    /// UI thread, at most once.
    pub completed: Box<dyn FnOnce(Option<DateTime>)>,
}

/// What a control asks the time picker of the platform to show.
pub struct TimePickRequest {
    pub anchor: Rect,
    /// The time of day shown first, since midnight.
    pub time: SignedDuration,
    /// Whether the picker shows 24 hours (`"24HourClock"`) rather than 12 with AM and PM.
    pub is_24_hour_clock: bool,
    /// The step of the minutes, from 1 to 59.
    pub minute_increment: u8,
    pub culture: CultureInfo,
    /// Gets the picked time of day (whole minutes), or `None` when the picker was dismissed; on
    /// the UI thread, at most once.
    pub completed: Box<dyn FnOnce(Option<SignedDuration>)>,
}

/// What a control asks the color picker of the platform to show.
pub struct ColorPickRequest {
    pub anchor: Rect,
    /// The color shown first.
    pub color: Color,
    /// Whether the user can change the alpha of the color.
    pub is_alpha_enabled: bool,
    /// Gets the picked color, or `None` when the picker was dismissed; on the UI thread, at most
    /// once. A picker that changes the color live (the color panel of macOS) reports the last one
    /// when it closes.
    pub completed: Box<dyn FnOnce(Option<Color>)>,
}

/// A font picked in the font picker of the platform.
#[derive(Clone, Debug, PartialEq)]
pub struct PickedFont {
    /// The family name, as a `FontFamily` takes it.
    pub family_name: String,
    /// The size in device-independent pixels; `None` when the picker has no size.
    pub size: Option<f64>,
}

/// What an application asks the font picker of the platform to show.
pub struct FontPickRequest {
    pub anchor: Rect,
    /// The family shown first.
    pub family_name: Option<String>,
    /// The size shown first, in device-independent pixels.
    pub size: Option<f64>,
    /// Gets the picked font, or `None` when the picker was dismissed; on the UI thread, at most
    /// once.
    pub completed: Box<dyn FnOnce(Option<PickedFont>)>,
}

/// One item of a list in the item picker of the platform.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlatformPickerItem {
    /// The text the platform shows for the item.
    pub text: String,
    /// Whether the item can be picked.
    pub is_enabled: bool,
}

/// What a control asks the item picker of the platform (a menu or a wheel) to show.
pub struct ItemPickRequest {
    pub anchor: Rect,
    /// A title for a picker that shows one (a sheet), as the header of a combo box.
    pub title: Option<String>,
    pub items: Vec<PlatformPickerItem>,
    /// The item shown as picked.
    pub selected_index: Option<usize>,
    /// Gets the index of the picked item, or `None` when the picker was dismissed; on the UI
    /// thread, at most once.
    pub completed: Box<dyn FnOnce(Option<usize>)>,
}

macro_rules! debug_request {
    ($type:ident { $($field:ident),* }) => {
        impl std::fmt::Debug for $type {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.debug_struct(stringify!($type))$(.field(stringify!($field), &self.$field))*.finish_non_exhaustive()
            }
        }
    };
}

debug_request!(DatePickRequest { anchor, date, min_date, max_date, first_day_of_week, calendar_identifier });
debug_request!(TimePickRequest { anchor, time, is_24_hour_clock, minute_increment });
debug_request!(ColorPickRequest { anchor, color, is_alpha_enabled });
debug_request!(FontPickRequest { anchor, family_name, size });
debug_request!(ItemPickRequest { anchor, title, items, selected_index });

/// The pickers of the platform, an optional feature of the platform implementation of a top level,
/// created on first use. One picker is open at a time.
///
/// A `pick_*` method returns whether the picker is shown; with `false` (the platform has no picker
/// of the kind, or cannot show one now) the request is dropped without its `completed` running and
/// the control opens its drawn flyout. The `completed` of a shown picker runs once, on the UI
/// thread, when the user picks a value or dismisses the picker, or when `dismiss` closes it.
pub trait IPlatformPickerImpl {
    /// Whether the platform has a picker of the kind.
    fn is_supported(&self, kind: PlatformPickerKind) -> bool;

    /// Whether the controls use the picker of the kind when `PlatformPicker.UseSystemPicker` is not
    /// set: `true` where users expect the picker of the platform (Android, iOS), `false` where it is
    /// an option (the color and font panels of macOS).
    fn is_default(&self, kind: PlatformPickerKind) -> bool;

    fn pick_date(&self, request: DatePickRequest) -> bool {
        let _ = request;
        false
    }

    fn pick_time(&self, request: TimePickRequest) -> bool {
        let _ = request;
        false
    }

    fn pick_color(&self, request: ColorPickRequest) -> bool {
        let _ = request;
        false
    }

    fn pick_font(&self, request: FontPickRequest) -> bool {
        let _ = request;
        false
    }

    fn pick_item(&self, request: ItemPickRequest) -> bool {
        let _ = request;
        false
    }

    /// Closes the open picker as dismissed; its `completed` runs with `None`.
    fn dismiss(&self);

    fn is_open(&self) -> bool;
}
