//! The layout system: measure/arrange and the layout manager.

mod bring_into_view_request;
mod effective_viewport_changed_event_args;
mod i_bring_into_view_layout_manager;
mod i_layout_manager;
mod i_layout_root;
mod layout_extensions;
mod layout_helper;
mod layout_information;
mod layout_manager;
mod layout_queue;
mod layoutable;
pub(crate) mod measure_hold;
mod min_max;
mod orientation;
#[cfg(feature = "language-binding")]
pub(crate) mod own_layout;
pub(crate) mod window_layout_arena;

pub use bring_into_view_request::BringIntoViewRequest;
pub use effective_viewport_changed_event_args::EffectiveViewportChangedEventArgs;
pub use i_bring_into_view_layout_manager::IBringIntoViewLayoutManager;
pub use i_layout_manager::ILayoutManager;
pub use i_layout_root::ILayoutRoot;
pub use layout_extensions::LayoutExtensions;
pub use layout_helper::LayoutHelper;
pub use layout_information::LayoutInformation;
pub(crate) use layout_manager::any_layout_pass_running;
pub use layout_manager::LayoutManager;
#[cfg(feature = "language-binding")]
pub use layoutable::LayoutPlaces;
#[cfg(test)]
pub(crate) use layoutable::WENT_ALONE;
pub use layoutable::{
    HorizontalAlignment, Layoutable, LayoutableImpl, LayoutableImplExt, LayoutableVTable, VerticalAlignment,
};
pub use measure_hold::MeasureHold;
pub use min_max::MinMax;
pub use orientation::Orientation;

#[cfg(any(test, feature = "testing"))]
pub mod testing;

#[cfg(test)]
mod layout_helper_tests;
#[cfg(test)]
mod hot_value_tests;
#[cfg(test)]
mod layout_manager_bring_into_view_tests;
#[cfg(all(test, feature = "language-binding"))]
mod layout_manager_look_tests;
#[cfg(test)]
mod layout_queue_tests;
#[cfg(test)]
mod layout_cost_tests;
#[cfg(test)]
mod layout_ways_tests;
#[cfg(all(test, feature = "language-binding"))]
mod own_layout_tests;
