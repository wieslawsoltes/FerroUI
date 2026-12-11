use ferroui_view::prelude::*;

fn preferred_gap() -> f64 { 8.0 }

fn lanes() -> Element {
    rsx! {
        StackPanel { name: "Lane", width: 240.0, height: 140.0,
            orientation: Orientation::Horizontal, spacing: preferred_gap(),
            // The first card has its own cross-axis alignment.
            Border { name: "First", width: 52.0, height: 30.0,
                horizontal_alignment: HorizontalAlignment::Left, background: "#BCD6F8" }
            Border { name: "Second", width: 52.0, height: 30.0,
                horizontal_alignment: HorizontalAlignment::Left, background: "#E5EDF9" }
        }
    }
}
