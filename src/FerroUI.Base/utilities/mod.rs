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

pub use ferroui_platform_core::utilities::math_utilities;
pub use ferroui_geometry::utilities as span_string_tokenizer;
pub use ferroui_geometry::{FormatError, SpanStringTokenizer};
pub use ferroui_geometry::SpanStringTokenizer as StringTokenizer;
pub use ferroui_markup_syntax::{character_reader, identifier_parser, keyword_parser, span_helpers, style_class_parser};
pub use character_reader::CharacterReader;
pub mod spring_solver;

pub use ferroui_platform_core::utilities::MathUtilities;
pub use spring_solver::SpringSolver;



mod absent_cell;
mod option_cell;
pub use absent_cell::{Absent, AbsentCell};
pub use option_cell::{OptionCell, RareCell};

pub use ferroui_platform_core::utilities::{
    clear_items, current_locale, current_ui_locale, locale, number_format, parent_locale, register_resting_buffers,
    release_free_pages, release_resting_buffers, rest_after_burst, set_current_locale, set_current_ui_locale, span,
    system_time_now, ArrayBuilder, ArraySlice, CalendarWeekRule, CancelEventArgs, CompareInfo, CompareOptions,
    CultureInfo, CultureTypes, DateTime, DateTimeFormatInfo, DateTimeFormatInfoRef, DateTimeFormatProvider,
    DateTimeKind, DateTimeOffset, DateTimeStyles, DayOfWeek, Decimal, DisposableLock, EventArgs, GregorianCalendar,
    ICompareRules, ICultureDataProvider, IsoWeek, LocalUtcOffsetProvider, Locale, MadeAhead, NumberFormatInfo,
    NumberParseError, NumberStyles, Promise, ReadOnlyMemory, RefCountable, RefCounted, ReleaseAtRest, ReleaseExcess,
    StringComparison, SynchronousCompletionAsyncResult, SynchronousCompletionAsyncResultSource, SystemTimeRangeError,
    TextInfo, ThreadBound, TimeZoneInfo, Uri, UriExtensions, UriFormatError, UriKind, UriRef, UriToUrlError,
    UtcNowProvider, ValueSpan, WeakRefCounted, RESTING_BUFFER_BYTES, RETAINED_BUFFER_BYTES,
};
#[cfg(any(test, feature = "testing"))]
pub use ferroui_platform_core::utilities::TestCultureDataProvider;

// --- collections ---

mod bidi_dictionary;
mod binary_search_extension;
mod ferro_property_dictionary;
mod mapped_array_slice;
mod object_pool;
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
pub use object_pool::ObjectPool;
pub use pooled_inline_list::{PooledInlineList, PooledInlineListEnumerator, PooledInlineListRawState};
pub use ref_counting_small_dictionary::RefCountingSmallDictionary;
pub use ref_tracking_dictionary::RefTrackingDictionary;
pub use single_or_queue::SingleOrQueue;
pub use small_dictionary::{InlineDictionary, InlineDictionaryEnumerator};
pub use value_single_or_list::ValueSingleOrList;

#[cfg(test)]
mod float_number_tests;
