//! ferroui-benchmarks
//!
//! The benchmarks of the framework (the counterpart of the benchmark
//! project of the upstream project): layout, styling, bindings, text,
//! rendering and collections. One file per upstream file, under the same
//! folders; each benchmark class is a struct whose constructor is the
//! constructor and the global setup of the class and whose methods are its
//! benchmarks, and each file registers its benchmarks with the harness
//! ([`harness`]) under the snake case of the upstream names.
//!
//! The crate measures with the clock of the standard library; see
//! `README.md` for how to run the benchmarks and [`harness`] for how they
//! are measured. Every benchmark also runs once in `cargo test` (one test
//! per benchmark class, in the file of the class).

pub mod harness;

#[cfg(feature = "suites")]
pub mod control_hierarchy_creator;
#[cfg(feature = "suites")]
pub mod test_binding_observable;
#[cfg(feature = "suites")]
pub mod test_root;
#[cfg(feature = "suites")]
pub mod test_styles;
#[cfg(feature = "suites")]
pub mod test_types;

#[cfg(feature = "suites")]
pub mod animations;
#[cfg(feature = "suites")]
pub mod base;
#[cfg(feature = "suites")]
pub mod compositor;
#[cfg(feature = "suites")]
pub mod data;
#[cfg(feature = "suites")]
pub mod declarative;
#[cfg(feature = "suites")]
pub mod layout;
#[cfg(feature = "suites")]
pub mod layout_subsystem;
#[cfg(feature = "suites")]
pub mod property_subsystem;
#[cfg(feature = "suites")]
pub mod markup;
#[cfg(feature = "suites")]
pub mod navigation;
#[cfg(feature = "suites")]
pub mod rendering;
#[cfg(feature = "suites")]
pub mod styling;
#[cfg(feature = "suites")]
pub mod styling_subsystem;
#[cfg(feature = "suites")]
pub mod text;
#[cfg(feature = "suites")]
pub mod themes;
#[cfg(feature = "suites")]
pub mod threading;
#[cfg(feature = "suites")]
pub mod traversal;
#[cfg(feature = "suites")]
pub mod trees;
#[cfg(feature = "suites")]
pub mod utilities;
#[cfg(feature = "suites")]
pub mod visuals;

#[cfg(feature = "suites")]
mod program;

#[cfg(feature = "suites")]
pub use program::{profile_text_layout, run};

#[cfg(feature = "suites")]
use harness::Registry;

/// Registers every benchmark of the crate, folder by folder.
#[cfg(feature = "suites")]
pub fn register(registry: &mut Registry) {
    animations::register(registry);
    base::register(registry);
    compositor::register(registry);
    data::register(registry);
    declarative::register(registry);
    layout::register(registry);
    layout_subsystem::register(registry);
    property_subsystem::register(registry);
    markup::register(registry);
    navigation::register(registry);
    rendering::register(registry);
    styling::register(registry);
    styling_subsystem::register(registry);
    text::register(registry);
    themes::register(registry);
    threading::register(registry);
    traversal::register(registry);
    trees::register(registry);
    utilities::register(registry);
    visuals::register(registry);
}
