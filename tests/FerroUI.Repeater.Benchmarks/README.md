# `ferroui-repeater-benchmarks`

Benchmark suite for `ferroui-controls-repeater` (`ItemsRepeater`, `RecyclePool`,
`ElementManager`, `StackLayout`, `UniformGridLayout`, `FlowLayout`, and `LinedFlowLayout`
in both regular measured mode and metadata fast-path mode), modeled after
`tests/FerroUI.TreeDataGrid.Benchmarks` and driven by `ferroui_benchmarks::harness`.

## Benchmark Classes

| Class | Coverage |
|---|---|
| `RecyclePoolBenchmarks` | Same-parent and multi-key pool reuse at pool sizes 10 and 64 |
| `ElementFactoryBenchmarks` | `ItemTemplateWrapper` and `RecyclingElementFactory` get/recycle cycles |
| `ElementManagerBenchmarks` | Forward/reverse sliding windows (`WindowSize=32,212`), stationary `on_begin_measure`, and in-window collection insert/remove |
| `FirstLayoutBenchmarks` | Cold create + first measure/arrange across 10,000 items for all 5 layout configurations |
| `LayoutAlgorithmBenchmarks` | Direct layout measure/arrange passes over synthetic `VirtualizingLayoutContext` hosts (isolating pure layout math from UI element creation) |
| `VirtualizationBenchmarks` | End-to-end 10,000-item `ItemsRepeater` inside `ScrollViewer` + `Window` (800×500) across all 5 layouts: create+layout, 1 px small scrolls, row scrolls, fast jump scrolls, reverse/upward scrolls, jitter scrolls, forced stationary layouts, insert/remove bursts, move bursts, layout switches, and detach/reattach |

## Running

```sh
# Smoke-test every registered benchmark
cargo test -p ferroui-repeater-benchmarks --lib

# Full release measurement (wall time + CPU instructions on macOS/Linux)
cargo test -p ferroui-repeater-benchmarks --release --lib run_benchmarks -- --ignored --nocapture --test-threads=1

# With allocation counting
cargo test -p ferroui-repeater-benchmarks --release --features count-allocations --lib run_benchmarks -- --ignored --nocapture --test-threads=1

# Filter a single class or benchmark
FERROUI_BENCH_FILTER=VirtualizationBenchmarks \
  cargo test -p ferroui-repeater-benchmarks --release --lib run_benchmarks -- --ignored --nocapture --test-threads=1
```
