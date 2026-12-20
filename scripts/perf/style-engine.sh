#!/bin/sh
# The benchmarks of the style engine, old beside new: scripts/perf/style-engine.sh [parts of names, with commas]
# FERROUI_STYLE_ENGINE=old|new runs one of the two.
cd "$(dirname "$0")/../.." || exit 1
FERROUI_STYLE_BENCH="$1" exec cargo test --offline --locked --release -p ferroui-base --lib -- \
    --ignored --nocapture --exact styling::bench::style_engine_benchmarks
