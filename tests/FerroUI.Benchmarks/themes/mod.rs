//! The benchmarks of the themes.

use crate::harness::Registry;

pub mod first_window_benchmark;
pub mod fluent_benchmark;
pub mod theme_benchmark;

pub fn register(registry: &mut Registry) {
    first_window_benchmark::register(registry);
    fluent_benchmark::register(registry);
    theme_benchmark::register(registry);
}
