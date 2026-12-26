//! The property value store: per-object storage and priority resolution of
//! styled property values.

mod binding_entry;
mod boxed_binding_entry;
mod boxed_local_value_binding_observer;
mod compact_store;
mod effective_value;
pub(crate) mod few;
mod follow_entry;
mod frame_priority;
#[cfg(all(test, feature = "language-binding"))]
mod given_values_tests;
mod hot_value;
mod immediate_value_frame;
mod local_value_binding_observer;
mod placed;
mod resource_entry;
mod setter_binding_entry;
pub(crate) mod shared_boxes;
mod template_shape;
// The rows of the transitions are its users.
mod transition_frame;
#[cfg(all(test, feature = "language-binding"))]
mod inherited_version_tests;
mod value_entry;
mod value_frame;
mod value_store;

pub(crate) use binding_entry::{BindingEntry, BindingSource};
pub(crate) use boxed_binding_entry::{AnimValue, AnimationBindingEntry, BoxedBindingEntry, BoxedSource};
pub(crate) use boxed_local_value_binding_observer::BoxedLocalValueBindingObserver;
pub(crate) use effective_value::{cast_effective_value, EffectiveValue, EffectiveValueDyn, ExplicitFns, UncommonFields};
#[cfg(test)]
pub(crate) use effective_value::TOLD_WITH_WHAT_FOLLOWS;
#[doc(hidden)]
pub use follow_entry::FollowRow;
pub(crate) use follow_entry::Followed;
pub(crate) use frame_priority::{FramePriority, FrameType};
pub(crate) use hot_value::{advance_metadata_generation, metadata_generation};
#[cfg(test)]
pub(crate) use hot_value::undisturbed;
#[doc(hidden)]
pub use hot_value::{HotStamp, HotValue};
pub use immediate_value_frame::ImmediateValueFrame;
pub(crate) use immediate_value_frame::FixedValueEntry;
pub(crate) use local_value_binding_observer::{DirectBindingObserver, DirectBoxedBindingObserver, LocalValueBindingObserver, OwnPropertyBinding};
pub(crate) use setter_binding_entry::SetterBindingEntry;
#[cfg(test)]
pub(crate) use template_shape::ShapeItem;
pub(crate) use template_shape::TemplateShape;
#[cfg(test)]
pub(crate) use transition_frame::Run as TransitionRun;
pub(crate) use value_entry::entry_ptr_eq;
pub use value_entry::IValueEntry;
pub(crate) use compact_store::bloom_bit;
#[cfg(feature = "language-binding")]
pub(crate) use compact_store::word_meta;
pub use value_store::StoreLayout;
#[cfg(feature = "language-binding")]
pub use value_store::inherited_version;
#[cfg(feature = "language-binding")]
pub(crate) use value_store::inherited_value_changes;
pub(crate) use value_frame::{frame_ptr_eq, SharedEntries, ValueFrame, ValueFrameBase};
pub(crate) use value_store::{is_one_going, ValueStore};
#[cfg(any(test, feature = "testing"))]
pub(crate) use value_store::{frames_and_rules, take_going_counts};
#[cfg(test)]
pub(crate) use value_store::{take_activators_asked, take_beginnings, take_endings, take_entries_lent, take_turns, LOOKED_FOR};
#[cfg(feature = "language-binding")]
pub(crate) use value_store::states_going;
