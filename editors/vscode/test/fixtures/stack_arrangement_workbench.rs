use ferroui_view::prelude::*;

fn cards() -> Element {
    rsx! {
        ReversibleStackPanel { name: "Row", width: 320.0, height: 70.0,
            orientation: Orientation::Horizontal, reverse_order: true, spacing: 12.0,
            Border { name: "First", width: 40.0, height: 38.0, background: "#BCD6F8" }
            // Preserve the authored control order and comment.
            Border { name: "Second", width: 50.0, height: 44.0, background: "#DBE8FB" }
            Border { name: "Third", width: 60.0, height: 42.0, background: "#E5EDF9" }
        }
    }
}
