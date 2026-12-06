use ferroui_controls::Dock;
use ferroui_view::prelude::*;

fn dashboard() -> Element {
    rsx! {
        DockPanel { name: "Dashboard", width: 240.0, height: 140.0,
            last_child_fill: true, horizontal_spacing: 8.0, vertical_spacing: 6.0,
            Border { name: "Rail", width: 56.0, DockPanel.dock: Dock::Left, background: "#BCD6F8" }
            // The final child keeps its authored edge while filling the remaining slot.
            Border { name: "Content", DockPanel.dock: Dock::Bottom, background: "#E5EDF9",
                TextBlock { width: 52.0, height: 24.0, text: "Inbox" }
            }
        }
    }
}
