//! The benchmarks of the utilities.

use crate::harness::Registry;

pub mod event_benchmarks;
pub mod ferro_property_dictionary_benchmarks;

pub fn register(registry: &mut Registry) {
    event_benchmarks::register(registry);
    ferro_property_dictionary_benchmarks::register(registry);
}
