//! The culture of .NET: the conventions it has, which may be of a region FerroUI has no data for, or changed by the user.

use crate::managed::for_call;
use ferroui_base::language_binding::ask_before_formatting;
use ferroui_base::utilities::{set_current_ui_locale, CalendarWeekRule, CultureInfo, DateTimeFormatInfo, DayOfWeek, ICultureDataProvider, Locale, NumberFormatInfo};
use ferroui_base::{FerroLocator, LocatorExtensions};
use ferroui_capi::{FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT};
use ferroui_capi_base::ferro_opaque_release;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_char;
use std::rc::Rc;
use std::str::Split;

/// What separates the values, and the parts of one that has several.
const VALUES: char = '\u{1f}';
const PARTS: char = '\u{1e}';

/// The values in the order .NET writes them: `scripts/generate_dotnet_bridge.py` reads it from the two functions below.
struct Values<'a>(Split<'a, char>);

// There are fifty calls of these: the code is there once.
impl<'a> Values<'a> {
    #[inline(never)]
    fn text(&mut self) -> &'a str {
        self.0.next().unwrap_or_default()
    }

    #[inline(never)]
    fn number(&mut self) -> i32 {
        self.text().parse().unwrap_or_default()
    }

    #[inline(never)]
    fn numbers(&mut self) -> Vec<i32> {
        self.text().split(PARTS).filter_map(|part| part.parse().ok()).collect()
    }

    #[inline(never)]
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
pub unsafe extern "C" fn ferro_avalonia_set_number_format(object: FerroHandle, property: i64, text: *const c_char, length: i64) -> FerroStatus {
    // SAFETY: the caller's.
    let Ok(text) = std::str::from_utf8(unsafe { std::slice::from_raw_parts(text.cast(), length as usize) }) else {
        return FERRO_INVALID_ARGUMENT;
    };
    crate::values::give(object, property, Some(Rc::new(numbers_of(&mut Values(text.split(VALUES))))))
}

/// What gives the conventions of the culture with the name `name` (UTF-8), or for an empty one those of the thread (`ferro_avalonia_set_conventions`), called in
/// that thread. It gives none for a name .NET does not know.
pub type FerroConventionsFn = Option<unsafe extern "C" fn(name: *const u8, length: i64)>;

/// What tells this thread the culture of .NET if it is another one now (`ferro_avalonia_set_culture`), called before a text is written or read in that thread:
/// a program may set it at any time, and nothing else says so.
pub type FerroFormatsFn = Option<unsafe extern "C" fn()>;

/// The conventions .NET gave for a culture: none for dates of another calendar.
type Conventions = (Rc<NumberFormatInfo>, Option<Rc<DateTimeFormatInfo>>);

/// The conventions of every culture of .NET but the one of the thread, each asked for once: a binding and a control may have a culture of their own.
struct OfNet {
    ask: unsafe extern "C" fn(name: *const u8, length: i64),
    known: RefCell<HashMap<String, Option<Conventions>>>,
}

impl OfNet {
    fn conventions(&self, locale: &Locale) -> Option<Conventions> {
        let name = locale.to_string();
        if let Some(known) = self.known.borrow().get(&name) {
            return known.clone();
        }
        let before = ASKED.replace(Asked::ForName(None));
        // SAFETY: the name has its length, and who gave the function says that it can be called.
        unsafe { (self.ask)(name.as_ptr(), name.len() as i64) };
        let Asked::ForName(given) = ASKED.replace(before) else { return None };
        self.known.borrow_mut().insert(name, given.clone());
        given
    }
}

impl ICultureDataProvider for OfNet {
    fn get_number_format_by_locale(&self, locale: &Locale) -> Option<Rc<NumberFormatInfo>> {
        self.conventions(locale).map(|(numbers, _)| numbers)
    }

    fn get_date_time_format_by_locale(&self, locale: &Locale) -> Option<Rc<DateTimeFormatInfo>> {
        self.conventions(locale)?.1
    }
}

/// What the conventions .NET gives are for.
enum Asked {
    /// The culture of the thread.
    ForThread,
    /// Another one, with what was given.
    ForName(Option<Conventions>),
}

/// Has FerroUI write and read numbers and dates in this thread as a culture of .NET does, and take the language of another: `text` (UTF-8) has the names of
/// the two. `conventions` is called when something is first written or read, which may be never, and for each other culture that is used; `formats` before each
/// text that is written or read with the culture of the thread.
///
/// # Safety
/// `text` has `length` bytes, and the two functions can be called as long as the thread runs.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_set_culture(text: *const c_char, length: i64, conventions: FerroConventionsFn, formats: FerroFormatsFn) -> FerroStatus {
    let Ok(length) = usize::try_from(length) else {
        return FERRO_INVALID_ARGUMENT;
    };
    // SAFETY: the caller's.
    let Ok(text) = std::str::from_utf8(unsafe { std::slice::from_raw_parts(text.cast(), length) }) else {
        return FERRO_INVALID_ARGUMENT;
    };
    ferroui_capi::call(|| {
        if let Some(ask) = conventions.filter(|_| FerroLocator::current().get_service::<dyn ICultureDataProvider>().is_none()) {
            let own: Rc<dyn ICultureDataProvider> = Rc::new(OfNet { ask, known: RefCell::default() });
            FerroLocator::current_mutable().bind::<dyn ICultureDataProvider>().to_constant(own);
        }
        let mut names = Values(text.split(VALUES));
        CultureInfo::set_current_formatting_with(CultureInfo::get_culture_info(names.text()), move || {
            if let Some(conventions) = conventions {
                // SAFETY: the caller's.
                unsafe { conventions("".as_ptr(), 0) }
            }
        });
        set_current_ui_locale(CultureInfo::get_culture_info(names.text()).locale().clone());
        FORMATS.set(formats);
        ask_before_formatting(formats.is_some().then_some(ask_net as fn()));
        if LAST.with_borrow(|last| last.as_ref().is_some_and(|last| last.name.is_none())) {
            LAST.take();
        }
    })
}

fn ask_net() {
    if let Some(formats) = for_call(FORMATS.with(Cell::get)) {
        // SAFETY: who gave the function says that it can be called.
        unsafe { formats() }
    }
}

/// Gives the culture that is asked for, which is mostly the one this thread writes and reads with, the conventions in `text` (UTF-8): those for numbers and, for
/// the Gregorian calendar, those for dates.
///
/// # Safety
/// `text` has `length` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_set_conventions(text: *const c_char, length: i64) -> FerroStatus {
    let Ok(length) = usize::try_from(length) else {
        return FERRO_INVALID_ARGUMENT;
    };
    // SAFETY: the caller's.
    let Ok(text) = std::str::from_utf8(unsafe { std::slice::from_raw_parts(text.cast(), length) }) else {
        return FERRO_INVALID_ARGUMENT;
    };
    ferroui_capi::call(|| {
        let mut values = Values(text.split(VALUES));
        let numbers = numbers_of(&mut values);
        let dates = (values.number() == 1).then(|| {
            let mut dates = (*DateTimeFormatInfo::invariant_info()).clone();
            dates_of(&mut values, &mut dates);
            dates
        });
        let is_for_thread = ASKED.with_borrow_mut(|asked| match asked {
            Asked::ForName(given) => {
                *given = Some((Rc::new(numbers.clone()), dates.clone().map(Rc::new)));
                false
            }
            Asked::ForThread => true,
        });
        if is_for_thread {
            let formatting = CultureInfo::current_formatting().with_number_format(numbers);
            CultureInfo::set_current_formatting(match dates {
                Some(dates) => formatting.with_date_time_format(dates),
                None => formatting,
            });
        }
    })
}

/// The culture .NET wrote or read a text in last.
struct Last {
    /// None for the current one.
    name: Option<Box<str>>,
    handle: FerroHandle,
}

impl Drop for Last {
    fn drop(&mut self) {
        ferro_opaque_release(self.handle);
    }
}

ferroui_base::ferro_thread_local! {
    static LAST: RefCell<Option<Last>> = const { RefCell::new(None) };
    static ASKED: RefCell<Asked> = const { RefCell::new(Asked::ForThread) };
    static FORMATS: Cell<FerroFormatsFn> = const { Cell::new(None) };
}

/// The handle of the culture with the name `name` (UTF-8), of the current one for NULL, 0 for a name that is no text. It is the one of the call before where
/// that was for the same culture, as it nearly always is, and valid until the next call of this thread. Any thread.
///
/// # Safety
/// `name` is NULL or has `length` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_culture(name: *const c_char, length: i64) -> FerroHandle {
    // SAFETY: the caller's.
    let name = (!name.is_null()).then(|| std::str::from_utf8(unsafe { std::slice::from_raw_parts(name.cast(), length as usize) }));
    let Ok(name) = name.transpose() else { return 0 };
    let known = LAST.with_borrow(|last| last.as_ref().filter(|last| last.name.as_deref() == name).map(|last| last.handle));
    known.unwrap_or_else(|| {
        // .NET may have another culture, and say so now.
        let culture = name.map_or_else(CultureInfo::current_formatting, CultureInfo::get_culture_info);
        let handle = ferroui_capi_base::opaque::insert(culture);
        LAST.set(Some(Last { name: name.map(Box::from), handle }));
        handle
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_base::utilities::current_locale;

    #[test]
    fn the_culture_of_the_last_call_is_given_again() {
        // SAFETY: the name has its length, or is NULL.
        let named = |name: &str| unsafe { ferro_avalonia_culture(name.as_ptr().cast(), name.len() as i64) };
        // SAFETY: as above.
        let current = || unsafe { ferro_avalonia_culture(std::ptr::null(), 0) };
        let german = named("de-DE");
        assert!(german != 0 && german == named("de-DE"));
        let now = current();
        assert!(now != 0 && now == current());
        assert!(named("de-DE") != 0);
    }

    /// Checks that a culture .NET has set since it told of one is that of the next text, and that one more is not told of twice.
    #[test]
    fn the_culture_is_asked_for_before_a_text_is_written() {
        ferroui_base::ferro_thread_local! { static OF_NET: Cell<(&'static str, i32)> = const { Cell::new(("en-GB", 0)) }; }
        fn tell() {
            let names = format!("{0}{VALUES}{0}", OF_NET.get().0);
            // SAFETY: the text has its length, and the function can always be called.
            assert_eq!(unsafe { ferro_avalonia_set_culture(names.as_ptr().cast(), names.len() as i64, None, Some(asked)) }, ferroui_capi::FERRO_OK);
        }
        unsafe extern "C" fn asked() {
            let (now, times) = OF_NET.get();
            OF_NET.set((now, times + 1));
            if current_locale().to_string() != now {
                tell();
            }
        }
        // Another test has the thread's culture after this one.
        std::thread::spawn(|| {
            tell();
            assert_eq!((CultureInfo::current_formatting().name(), OF_NET.get().1), ("en-GB", 1));
            OF_NET.set(("de-DE", 0));
            assert_eq!(current_locale().to_string(), "en-GB");
            assert_eq!((CultureInfo::current_formatting().name(), current_locale().to_string().as_str(), OF_NET.get().1), ("de-DE", "de-DE", 1));
            // .NET tells of one while its handle is asked for, too.
            OF_NET.set(("fr-FR", 0));
            // SAFETY: NULL is the culture of the thread.
            assert_ne!(unsafe { ferro_avalonia_culture(std::ptr::null(), 0) }, 0);
            assert_eq!((CultureInfo::current_formatting().name(), current_locale().to_string().as_str()), ("fr-FR", "fr-FR"));
        })
        .join()
        .unwrap();
    }
}
