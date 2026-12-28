//! Pure platform-core utilities: memory slices, thread-affinity guards, URIs,
//! locales, date/time, decimals, number formatting, and resting-buffer lifecycle.

pub use ferroui_geometry::{FormatError, SpanStringTokenizer};
pub use ferroui_markup_syntax::span_helpers;
pub use ferroui_system::collections::SharedSort;
pub use ferroui_system::events::{HandlerEntry, HandlerList, HandlerSnapshot};
pub use icu_locale_core::{locale, Locale};

/// The owner of what an immutable value shares with its copies.
#[cfg(feature = "values-on-any-thread")]
pub type ValueRc<T> = std::sync::Arc<T>;
/// The owner of what an immutable value shares with its copies.
#[cfg(not(feature = "values-on-any-thread"))]
pub type ValueRc<T> = std::rc::Rc<T>;

mod array_builder;
mod array_slice;
mod cancel_event_args;
mod compare_info;
pub mod composite_format_error;
mod culture_info;
mod current_locale;
mod date_time;
mod date_time_format;
mod date_time_format_info;
mod date_time_kind;
mod date_time_offset;
mod date_time_styles;
mod day_of_week;
mod decimal;
mod disposable_lock;
mod event_args;
mod gregorian_calendar;
mod i_culture_data_provider;
mod made_ahead;
pub mod math_utilities;
pub mod number_format;
mod number_format_info;
mod number_styles;
mod option_cell;
mod read_only_memory;
mod ref_countable;
mod release_excess;
mod resting;
mod scroll_physics;
pub mod span;
pub mod spring_solver;
mod stored_call;
mod synchronous_completion_async_result;
#[cfg(any(test, feature = "testing"))]
mod test_culture_data_provider;
mod text_info;
mod thread_bound;
mod time_span;
mod time_zone_info;
mod uri;
mod uri_extensions;
mod uri_ref;
mod value_span;

#[cfg(test)]
mod date_time_net_data;
#[cfg(test)]
mod date_time_net_tests;
#[cfg(test)]
mod date_time_tests;
#[cfg(test)]
mod number_format_net_tests;

pub use array_builder::ArrayBuilder;
pub use array_slice::ArraySlice;
pub use cancel_event_args::CancelEventArgs;
pub use compare_info::{CompareInfo, CompareOptions, ICompareRules, StringComparison};
pub use composite_format_error::FormatError as CompositeFormatError;
pub use culture_info::{parent_locale, CultureInfo, CultureTypes};
#[cfg(feature = "language-binding")]
#[doc(hidden)]
pub use current_locale::ask_before_formatting;
pub use current_locale::{current_locale, current_ui_locale, set_current_locale, set_current_ui_locale};
pub use date_time::{system_time_now, DateTime, SystemTimeRangeError, UtcNowProvider};
pub use date_time_format_info::{CalendarWeekRule, DateTimeFormatInfo, DateTimeFormatInfoRef, DateTimeFormatProvider};
pub use date_time_kind::DateTimeKind;
pub use date_time_offset::DateTimeOffset;
pub use date_time_styles::DateTimeStyles;
pub use day_of_week::DayOfWeek;
pub use decimal::Decimal;
pub use disposable_lock::DisposableLock;
pub use event_args::EventArgs;
pub use gregorian_calendar::{GregorianCalendar, IsoWeek};
pub use i_culture_data_provider::ICultureDataProvider;
#[doc(hidden)]
pub use made_ahead::{MadeAhead, Promise};
pub use math_utilities::MathUtilities;
pub use number_format::NumberParseError;
pub use number_format_info::NumberFormatInfo;
pub use number_styles::NumberStyles;
#[cfg(any(test, feature = "test-probes"))]
#[doc(hidden)]
pub use option_cell::READ_BY_TAKING;
pub use option_cell::{CountedHandle, OptionCell, RareCell, WeakOptionCellValue};
pub use read_only_memory::ReadOnlyMemory;
pub use ref_countable::{RefCountable, RefCounted, WeakRefCounted};
pub use release_excess::{clear_items, ReleaseExcess, RETAINED_BUFFER_BYTES};
pub use resting::{
    register_resting_buffers, release_free_pages, release_resting_buffers, rest_after_burst, ReleaseAtRest,
    RESTING_BUFFER_BYTES,
};
pub use scroll_physics::{rubber_band_distance, rubber_band_pull};
pub use spring_solver::SpringSolver;
pub use stored_call::{Call1, Call2};
pub use synchronous_completion_async_result::{
    SynchronousCompletionAsyncResult, SynchronousCompletionAsyncResultSource,
};
#[cfg(any(test, feature = "testing"))]
pub use test_culture_data_provider::TestCultureDataProvider;
pub use text_info::TextInfo;
pub use thread_bound::ThreadBound;
pub use time_span::{NegativeDurationError, SignedDuration};
pub use time_zone_info::{LocalUtcOffsetProvider, TimeZoneInfo};
pub use uri::{Uri, UriFormatError, UriKind, UriToUrlError};
pub use uri_extensions::{register_extra_asset_scheme_predicate, UriExtensions};
pub use uri_ref::UriRef;
pub use value_span::ValueSpan;
