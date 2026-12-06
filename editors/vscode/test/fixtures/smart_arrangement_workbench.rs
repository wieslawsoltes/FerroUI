use ferroui_view::prelude::*;

fn cards() -> Element {
    rsx! {
        Grid { width: 420.0, height: 140.0, row_definitions: "100,40",
            Canvas { name: "Layout",
                Border { name: "First", Canvas.left: 24.0, Canvas.top: 20.0, width: 48.0, height: 40.0, background: "#BCD6F8" }
                // Keep the comments and the cross-axis placement.
                Border { name: "Second", Canvas.left: 116.0, Canvas.top: 20.0, width: 64.0, height: 40.0, background: "#DBE8FB" }
                Border { name: "Third", Canvas.left: 252.0, Canvas.top: 20.0, width: 78.0, height: 40.0, background: "#E5EDF9" }
            }
            Canvas { Grid.row: 1,
                Border { name: "Outside", Canvas.left: 16.0, Canvas.top: 4.0, width: 48.0, height: 28.0, background: "#EAF3EE" }
            }
        }
    }
}
