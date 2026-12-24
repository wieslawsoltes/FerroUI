//! The rendering benchmarks.

use crate::harness::Registry;

pub mod image_cache_benchmark;
pub mod shape_rendering;
pub mod skia_drawing;

pub fn register(registry: &mut Registry) {
    image_cache_benchmark::register(registry);
    shape_rendering::register(registry);
    skia_drawing::register(registry);
}
