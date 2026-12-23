use ferroui_view::prelude::*;

fn palette() -> Element {
    rsx! {
        WrapPanel { name: "Palette", width: 240.0, height: 120.0,
            orientation: Orientation::Horizontal, item_width: 72.0, item_spacing: 8.0, line_spacing: 6.0,
            // The same cards must remain in source order at both item sizes.
            Border { name: "First", width: 60.0, height: 28.0, background: "#BCD6F8" }
            Border { name: "Second", width: 64.0, height: 28.0, background: "#DBE8FB" }
            Border { name: "Third", width: 58.0, height: 28.0, background: "#E5EDF9" }
        }
    }
}
