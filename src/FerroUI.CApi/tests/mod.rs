//! Tests of the ABI, called as a binding calls it. UI objects belong to one thread per process,
//! and the test harness runs each test on a thread of its own, so every UI call of a test runs on
//! one thread that the tests share ([`support::ui`]).

mod abi_tests;
#[cfg(any(feature = "animations", feature = "transitions", feature = "composition-animations"))]
mod animations_tests;
#[cfg(feature = "accessibility")]
mod automation_tests;
mod events_tests;
mod foreign_tests;
mod frame_tests;
mod header_tests;
mod hosted_tests;
#[cfg(feature = "images")]
mod images_tests;
#[cfg(feature = "input")]
mod input_tests;
#[cfg(feature = "images")]
mod memory_renderer;
mod markup_tests;
mod osprey_tests;
mod signals_tests;
mod support;
#[cfg(feature = "drawing")]
mod text_geometry_tests;
mod tree_tests;
mod types_tests;
mod values_tests;
