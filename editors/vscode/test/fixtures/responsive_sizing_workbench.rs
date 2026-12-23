use ferroui_view::prelude::*;

fn preferred_width() -> f64 { 120.0 }

fn review_queue() -> Element {
    rsx! {
        Grid { name: "Workspace", row_definitions: "*,Auto,Auto",
            // This local width has independent minimum and maximum bounds.
            Border { name: "Card", width: 140.0, min_width: 80.0, max_width: 220.0, height: 56.0,
                horizontal_alignment: HorizontalAlignment::Left, background: "#EAF1FB",
                TextBlock { width: 96.0, height: 32.0, text: "Review queue" }
            }
            Border { name: "Protected", Grid.row: 1, width: preferred_width(), height: 20.0 }
            StackPanel { name: "Flow", Grid.row: 2, orientation: Orientation::Vertical,
                Border { name: "FlowCard", width: 90.0, height: 22.0, background: "#EFF1FB" }
            }
        }
    }
}
