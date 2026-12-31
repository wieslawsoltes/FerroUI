//! Entry point for `ferroui-repeater-benchmarks`.
//!
//! ```sh
//! cargo test -p ferroui-repeater-benchmarks --release --lib run_benchmarks -- --ignored --nocapture --test-threads=1
//! FERROUI_BENCH_FILTER=VirtualizationBenchmarks \
//!     cargo test -p ferroui-repeater-benchmarks --release --lib run_benchmarks -- --ignored --nocapture --test-threads=1
//! ```

use ferroui_benchmarks::harness;

/// Measures the benchmarks selected by `FERROUI_BENCH_*` and prints the summary table.
pub fn run() {
    harness::run(crate::register);
}

#[cfg(test)]
mod tests {
    use ferroui_benchmarks::harness::Registry;
    use std::collections::HashSet;

    #[test]
    #[ignore = "measures every benchmark the environment selects; run it alone in an optimised build"]
    fn run_benchmarks() {
        super::run();
    }

    #[test]
    fn every_benchmark_has_a_name_of_its_own() {
        let mut registry = Registry::new();
        crate::register(&mut registry);
        assert!(!registry.is_empty(), "the crate registers benchmarks");

        let mut names = HashSet::new();
        for descriptor in registry.descriptors() {
            assert!(descriptor.operations_per_invoke > 0);
            assert!(
                names.insert(descriptor.full_name()),
                "{} is registered twice",
                descriptor.full_name()
            );
        }
    }
}
