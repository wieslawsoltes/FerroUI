//! Cold create + initial layout benchmarks for `ItemsRepeater` across all 5 built-in layout
//! modes (`Stack`, `UniformGrid`, `Flow`, `LinedFlow`, and `LinedFlowMetadata`), matching
//! `FirstLayoutBenchmarks` in `tests/FerroUI.TreeDataGrid.Benchmarks`.

use crate::virtualization_benchmarks::{LayoutKind, VirtualizationBenchmarks};
use ferroui_benchmarks::harness::Registry;

pub fn register(registry: &mut Registry) {
    let mut class = registry.class("repeater", "FirstLayoutBenchmarks");
    for kind in LayoutKind::ALL {
        let params = format!("Layout={}", kind.label());
        class.benchmark(
            "first_layout_10k_items",
            params.clone(),
            move || VirtualizationBenchmarks::new(kind),
            |b| b.create_and_layout_10k(),
        );
        class.benchmark(
            "first_layout_1k_items",
            params,
            move || VirtualizationBenchmarks::new(kind),
            |b| b.create_and_layout_1k(),
        );
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn first_layout_benchmarks() {
        ferroui_benchmarks::harness::smoke_class(super::register, "FirstLayoutBenchmarks");
    }
}
