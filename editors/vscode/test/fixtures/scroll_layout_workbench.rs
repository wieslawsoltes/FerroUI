use ferroui_view::prelude::*;

fn inbox() -> Element {
    rsx! {
        Grid { width: 260.0, height: 164.0, row_definitions: "136,28",
            ScrollViewer { name: "InboxScroll", width: 240.0, height: 120.0,
                StackPanel { height: 360.0, spacing: 8.0,
                    TextBlock { name: "Heading", height: 32.0, text: "Inbox" }
                    Border { height: 102.0, background: "#BCD6F8", TextBlock { text: "Open" } }
                    Border { height: 102.0, background: "#DBE8FB", TextBlock { text: "Waiting" } }
                    Border { height: 98.0, background: "#E5EDF9", TextBlock { text: "Closed" } }
                }
            }
            TextBlock { name: "Outside", Grid.row: 1, text: "Outside the scroll viewport" }
        }
    }
}
