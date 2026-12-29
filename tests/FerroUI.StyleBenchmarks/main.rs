//! The benchmarks of styles on real controls: what an application does all the time, under the themes applications have.
//! `scripts/perf/style-engine.py` builds and runs them, with those of the engine alone (`styling/bench_tests.rs` of the base
//! crate), compares the two engines and guards the counts.
//!
//! The window is a root that draws nothing, with the global styles of an application above it; the fonts and the text
//! shaper are those of the tests.

#[path = "harness.rs"]
mod harness;
#[path = "../FerroUI.Benchmarks/test_root.rs"]
#[allow(dead_code)]
mod test_root;

mod elements;
mod events;
mod gone;
mod hits;
mod scene;
mod selectors;
mod start;
mod states;
mod themes;
mod values;
mod window;

use ferroui_base::memory;
use ferroui_base::styling::testing::use_new_engine;
use harness::Run;

fn main() {
    if std::env::var_os("FERROUI_STYLE_WHY").is_some() {
        return states::why();
    }
    let run = Run::of_environment(use_new_engine);
    elements::run(&run);
    window::run(&run);
    events::run(&run);
    states::run(&run);
    themes::run(&run);
    values::run(&run);
    selectors::run(&run);
    start::run(&run);
    hits::run(&run);
    gone::run(&run);
}
