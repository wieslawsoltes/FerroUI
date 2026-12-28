//! What a window on Metal shows depends on its state alone, whatever happened before (`window_histories`).

#[path = "../../../FerroUI.Skia.Core/unit_tests/window_histories_metal.rs"]
mod window_histories_metal;

#[test]
fn a_window_on_the_gpu_shows_its_state_whatever_happened_before() {
    window_histories_metal::check_on_metal(std::sync::Arc::new(crate::GraphiteMetalGpuFactory), [0; 5]);
}
