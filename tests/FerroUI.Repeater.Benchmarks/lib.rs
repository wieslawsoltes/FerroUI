//! `ferroui-repeater-benchmarks`
//!
//! Full benchmark suite for [`ferroui_controls_repeater::ItemsRepeater`] and all four built-in
//! virtualizing layouts (`StackLayout`, `UniformGridLayout`, `FlowLayout`, and `LinedFlowLayout`
//! in both regular measured mode and metadata fast-path mode), modeled on
//! `tests/FerroUI.TreeDataGrid.Benchmarks` and driven by `ferroui_benchmarks::harness`.

#[cfg(feature = "layout-benchmarks")]
pub mod element_manager_benchmarks;
#[cfg(feature = "layout-benchmarks")]
pub mod first_layout_benchmarks;
#[cfg(feature = "layout-benchmarks")]
pub mod layout_algorithm_benchmarks;
#[cfg(feature = "layout-benchmarks")]
pub mod recycle_pool_benchmarks;
#[cfg(feature = "layout-benchmarks")]
pub mod virtualization_benchmarks;

#[cfg(feature = "layout-benchmarks")]
mod program;

#[cfg(feature = "layout-benchmarks")]
pub use program::run;

#[cfg(feature = "layout-benchmarks")]
use ferroui_benchmarks::harness::Registry;

/// Registers every benchmark of the crate, class by class.
#[cfg(feature = "layout-benchmarks")]
pub fn register(registry: &mut Registry) {
    recycle_pool_benchmarks::register(registry);
    element_manager_benchmarks::register(registry);
    first_layout_benchmarks::register(registry);
    layout_algorithm_benchmarks::register(registry);
    virtualization_benchmarks::register(registry);
}
