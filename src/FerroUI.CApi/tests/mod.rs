//! Tests of the ABI, called as a binding calls it. UI objects belong to one thread per process,
//! and the test harness runs each test on a thread of its own, so every UI call of a test runs on
//! one thread that the tests share ([`support::ui`]).

mod abi_tests;
#[cfg(feature = "collections")]
#[cfg(feature = "collections")]
mod collections_tests;
#[cfg(feature = "diagnostics")]
mod diagnostics_tests;
#[cfg(feature = "assets")]
mod assets_tests;
#[cfg(feature = "api-table")]
mod api_tests;
#[cfg(feature = "compiled-markup")]
mod compiled_tests;
#[cfg(any(feature = "animations", feature = "transitions", feature = "composition-animations"))]
mod animations_tests;
#[cfg(feature = "capture")]
mod capture_tests;
#[cfg(feature = "accessibility")]
mod automation_tests;
mod events_tests;
mod foreign_tests;
mod frame_tests;
mod header_tests;
#[cfg(feature = "host-frames")]
mod host_frames_tests;
mod hosted_tests;
#[cfg(feature = "lifetimes")]
mod lifetimes_tests;
#[cfg(feature = "images")]
mod images_tests;
#[cfg(feature = "input")]
mod input_tests;
#[cfg(feature = "images")]
mod memory_renderer;
mod markup_tests;
#[cfg(feature = "operations")]
mod operation_tests;
mod osprey_tests;
#[cfg(feature = "services")]
#[cfg(feature = "services")]
mod services_tests;
mod signals_tests;
mod support;
#[cfg(feature = "system")]
mod system_tests;
#[cfg(feature = "theming")]
mod theming_tests;
#[cfg(feature = "values")]
mod tagged_tests;
#[cfg(feature = "drawing")]
mod text_geometry_tests;
mod tree_tests;
mod types_tests;
mod values_tests;
