//! Internal and public helper types.

mod boolean_boxes;
mod byte_size_helper;
mod i_weak_event_subscriber;
mod weak_event;
mod weak_event_handler_manager;
mod weak_events;

pub use boolean_boxes::BooleanBoxes;
pub use byte_size_helper::ByteSizeHelper;
pub use ferroui_system::collections::SharedSort;
pub use ferroui_system::events::{HandlerEntry, HandlerList, HandlerSnapshot};
pub use i_weak_event_subscriber::{
    IWeakEventSubscriber, TargetWeakEventSubscriber, WeakEventSubscriber, WeakEventSubscriberHandler,
};
pub use weak_event::{WeakEvent, WeakEventArgs, WeakEventHandler, WeakEventSender};
pub use weak_event_handler_manager::{WeakEventHandlerManager, WeakEventHandlerTarget};
pub use weak_events::WeakEvents;
mod weak_hash_list;
pub use weak_hash_list::WeakHashList;
mod synchronous_completion_async_result;
pub use synchronous_completion_async_result::{
    SynchronousCompletionAsyncResult, SynchronousCompletionAsyncResultSource,
};

pub mod math_utilities;
pub use ferroui_markup_syntax::span_helpers;
pub use ferroui_geometry::utilities as span_string_tokenizer;
pub mod spring_solver;

pub use math_utilities::MathUtilities;
pub use ferroui_geometry::SpanStringTokenizer as StringTokenizer;
pub use spring_solver::SpringSolver;
pub use ferroui_geometry::{FormatError, SpanStringTokenizer};

/// The owner of what an immutable value shares with its copies. The C ABI has values that belong to no thread; a program in Rust keeps them on the
/// thread of the elements they are given to, where a count that is not atomic is enough.
#[cfg(feature = "values-on-any-thread")]
pub(crate) type ValueRc<T> = std::sync::Arc<T>;
#[cfg(not(feature = "values-on-any-thread"))]
pub(crate) type ValueRc<T> = std::rc::Rc<T>;

mod uri;
mod uri_ref;

pub use uri::{Uri, UriFormatError, UriKind, UriToUrlError};
pub use uri_ref::UriRef;

mod disposable_lock;
mod made_ahead;
mod absent_cell;
mod option_cell;
mod ref_countable;
mod release_excess;
mod resting;
mod uri_extensions;

pub use disposable_lock::DisposableLock;
#[doc(hidden)]
pub use made_ahead::{MadeAhead, Promise};
pub use absent_cell::{Absent, AbsentCell};
pub use option_cell::{OptionCell, RareCell};
pub use ref_countable::{RefCountable, RefCounted, WeakRefCounted};
pub(crate) use release_excess::clear_items;
pub use release_excess::{ReleaseExcess, RETAINED_BUFFER_BYTES};
pub use resting::{
    register_resting_buffers, release_free_pages, release_resting_buffers, rest_after_burst, ReleaseAtRest,
    RESTING_BUFFER_BYTES,
};
mod thread_bound;
pub use thread_bound::ThreadBound;
pub use uri_extensions::UriExtensions;

pub use ferroui_markup_syntax::{character_reader, identifier_parser, keyword_parser, style_class_parser};
mod cancel_event_args;
mod event_args;
pub use cancel_event_args::CancelEventArgs;
pub use event_args::EventArgs;
pub use character_reader::CharacterReader;

// --- text support ---

mod array_builder;
mod array_slice;
mod culture_info;
mod current_locale;
mod read_only_memory;
pub(crate) mod span;
mod value_span;

pub use array_builder::ArrayBuilder;
pub use array_slice::ArraySlice;
pub(crate) use culture_info::parent_locale;
pub use culture_info::{CultureInfo, CultureTypes};
pub use current_locale::{current_locale, current_ui_locale, set_current_locale, set_current_ui_locale};
// The identity of a culture in the text and font API, the `Language` properties and the
// ambient locale of a thread (C5 of #423): ICU4X's locale, with its `locale!` macro.
pub use icu_locale_core::{locale, Locale};
mod compare_info;
pub use compare_info::{CompareInfo, CompareOptions, ICompareRules, StringComparison};
pub use read_only_memory::ReadOnlyMemory;
pub use value_span::ValueSpan;

// --- collections ---

mod bidi_dictionary;
mod binary_search_extension;
mod ferro_property_dictionary;
mod mapped_array_slice;
mod pooled_inline_list;
mod ref_counting_small_dictionary;
mod ref_tracking_dictionary;
mod single_or_queue;
mod small_dictionary;
mod value_single_or_list;

#[cfg(test)]
mod safe_enumerable_ferro_list_tests;
#[cfg(test)]
mod string_splitter_tests;

pub use bidi_dictionary::BidiDictionary;
pub use binary_search_extension::BinarySearchExtension;
pub use ferro_property_dictionary::FerroPropertyDictionary;
pub use mapped_array_slice::MappedArraySlice;
mod object_pool;
pub use object_pool::ObjectPool;
pub use pooled_inline_list::{PooledInlineList, PooledInlineListEnumerator, PooledInlineListRawState};
pub use ref_counting_small_dictionary::RefCountingSmallDictionary;
pub use ref_tracking_dictionary::RefTrackingDictionary;
pub use single_or_queue::SingleOrQueue;
pub use small_dictionary::{InlineDictionary, InlineDictionaryEnumerator};
pub use value_single_or_list::ValueSingleOrList;

// --- date and time ---

mod date_time;
mod date_time_format;
mod date_time_format_info;
mod date_time_kind;
mod date_time_offset;
mod date_time_styles;
mod day_of_week;
mod gregorian_calendar;
mod i_culture_data_provider;
#[cfg(any(test, feature = "testing"))]
mod test_culture_data_provider;
mod text_info;
mod time_zone_info;

#[cfg(test)]
mod date_time_net_data;
#[cfg(test)]
mod date_time_net_tests;
#[cfg(test)]
mod date_time_tests;

pub use date_time::{system_time_now, DateTime, SystemTimeRangeError, UtcNowProvider};
pub use date_time_format_info::{CalendarWeekRule, DateTimeFormatInfo, DateTimeFormatInfoRef, DateTimeFormatProvider};
pub use date_time_kind::DateTimeKind;
pub use date_time_offset::DateTimeOffset;
pub use date_time_styles::DateTimeStyles;
pub use day_of_week::DayOfWeek;
pub use gregorian_calendar::{GregorianCalendar, IsoWeek};
pub use i_culture_data_provider::ICultureDataProvider;
#[cfg(any(test, feature = "testing"))]
pub use test_culture_data_provider::TestCultureDataProvider;
pub use text_info::TextInfo;
pub use time_zone_info::{LocalUtcOffsetProvider, TimeZoneInfo};

// --- numbers ---

mod decimal;
pub mod number_format;
mod number_format_info;
mod number_styles;

#[cfg(test)]
mod number_format_net_tests;

pub use decimal::Decimal;
pub use number_format::NumberParseError;
pub use number_format_info::NumberFormatInfo;
pub use number_styles::NumberStyles;

#[cfg(test)]
mod float_number_tests;
