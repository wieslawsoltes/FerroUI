//! The animation benchmarks.

use crate::harness::Registry;

pub mod keyframe_animation_benchmark;
pub mod transition_benchmark;

pub fn register(registry: &mut Registry) {
    keyframe_animation_benchmark::register(registry);
    transition_benchmark::register(registry);
}
