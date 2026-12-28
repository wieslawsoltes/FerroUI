//! The benchmarks of the dispatcher.

use crate::harness::Registry;

pub mod dispatcher_benchmark;

pub fn register(registry: &mut Registry) {
    dispatcher_benchmark::register(registry);
}
