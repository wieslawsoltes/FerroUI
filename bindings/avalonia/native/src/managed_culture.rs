//! The culture of .NET: the conventions it has, which may be of a region FerroUI has no data for, or changed by the user.

use ferroui_base::utilities::{set_current_ui_locale, CalendarWeekRule, CultureInfo, DateTimeFormatInfo, DayOfWeek, NumberFormatInfo};
use ferroui_capi::{FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT};
use std::rc::Rc;
use std::str::Split;

/// What separates the values, and the parts of one that has several.
const VALUES: char = '\u{1f}';
const PARTS: char = '\u{1e}';

/// The values in the order `FerroCulture` of .NET writes them.
struct Values<'a>(Split<'a, char>);

impl<'a> Values<'a> {
    fn text(&mut self) -> &'a str {
        self.0.next().unwrap_or_default()
    }

    fn number(&mut self) -> i32 {
        self.text().parse().unwrap_or_default()
    }

    fn numbers(&mut self) -> Vec<i32> {
        self.text().split(PARTS).filter_map(|part| part.parse().ok()).collect()
    }

    fn names<const N: usize>(&mut self) -> [String; N] {
        let mut parts = self.text().split(PARTS);
        std::array::from_fn(|_| parts.next().unwrap_or_default().to_owned())
    }
}

fn numbers_of(values: &mut Values<'_>) -> NumberFormatInfo {
    let mut info = NumberFormatInfo::new();
    info.set_currency_decimal_separator(values.text());
    info.set_currency_group_separator(values.text());
    info.set_currency_symbol(values.text());
    info.set_nan_symbol(values.text());
    info.set_negative_infinity_symbol(values.text());
    info.set_negative_sign(values.text());
    info.set_number_decimal_separator(values.text());
    info.set_number_group_separator(values.text());
    info.set_percent_decimal_separator(values.text());
    info.set_percent_group_separator(values.text());
    info.set_percent_symbol(values.text());
    info.set_per_mille_symbol(values.text());
    info.set_positive_infinity_symbol(values.text());
    info.set_positive_sign(values.text());
    info.set_currency_decimal_digits(values.number());
    info.set_currency_negative_pattern(values.number());
    info.set_currency_positive_pattern(values.number());
    info.set_number_decimal_digits(values.number());
    info.set_number_negative_pattern(values.number());
    info.set_percent_decimal_digits(values.number());
    info.set_percent_negative_pattern(values.number());
    info.set_percent_positive_pattern(values.number());
    info.set_currency_group_sizes(&values.numbers());
    info.set_number_group_sizes(&values.numbers());
    info.set_percent_group_sizes(&values.numbers());
    info
}

fn dates_of(values: &mut Values<'_>, info: &mut DateTimeFormatInfo) {
    info.set_short_date_pattern(values.text());
    info.set_long_date_pattern(values.text());
    info.set_short_time_pattern(values.text());
    info.set_long_time_pattern(values.text());
    info.set_month_day_pattern(values.text());
    info.set_year_month_pattern(values.text());
    info.set_am_designator(values.text());
    info.set_pm_designator(values.text());
    info.set_date_separator(values.text());
    info.set_time_separator(values.text());
    info.set_first_day_of_week(DayOfWeek::from_i32(values.number()).unwrap_or_default());
    info.set_calendar_week_rule(match values.number() {
        1 => CalendarWeekRule::FirstFullWeek,
        2 => CalendarWeekRule::FirstFourDayWeek,
        _ => CalendarWeekRule::FirstDay,
    });
    info.set_day_names(values.names());
    info.set_abbreviated_day_names(values.names());
    info.set_shortest_day_names(values.names());
    info.set_month_names(values.names());
    info.set_abbreviated_month_names(values.names());
    info.set_month_genitive_names(values.names());
    info.set_abbreviated_month_genitive_names(values.names());
}

/// Gives a property of FerroUI the conventions for numbers in `text` (UTF-8). UI thread only.
///
/// # Safety
/// `text` has `length` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_set_number_format(object: FerroHandle, property: i64, text: *const u8, length: i64) -> FerroStatus {
    // SAFETY: the caller's.
    let Ok(text) = std::str::from_utf8(unsafe { std::slice::from_raw_parts(text, length as usize) }) else {
        return FERRO_INVALID_ARGUMENT;
    };
    crate::values::give(object, property, Some(Rc::new(numbers_of(&mut Values(text.split(VALUES))))))
}

/// Has FerroUI write and read numbers and dates as a culture of .NET does, and take the language of another: `text` (UTF-8) has the
/// names of the two, the conventions for numbers and, for the Gregorian calendar, those for dates. The thread that is or will be the
/// UI thread only, best before it is: controls take the conventions when they are first used.
///
/// # Safety
/// `text` has `length` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_set_culture(text: *const u8, length: i64) -> FerroStatus {
    let Ok(length) = usize::try_from(length) else {
        return FERRO_INVALID_ARGUMENT;
    };
    // SAFETY: the caller's.
    let Ok(text) = std::str::from_utf8(unsafe { std::slice::from_raw_parts(text, length) }) else {
        return FERRO_INVALID_ARGUMENT;
    };
    ferroui_capi::call(|| {
        let mut values = Values(text.split(VALUES));
        let formatting = CultureInfo::get_culture_info(values.text());
        let language = CultureInfo::get_culture_info(values.text());
        let mut formatting = formatting.with_number_format(numbers_of(&mut values));
        if values.number() == 1 {
            let mut dates = (*formatting.date_time_format()).clone();
            dates_of(&mut values, &mut dates);
            formatting = formatting.with_date_time_format(dates);
        }
        CultureInfo::set_current_formatting(formatting);
        set_current_ui_locale(language.locale().clone());
    })
}
