fn view() -> Element {
    rsx! {
        Grid { column_definitions: "*,*",
            Border { grid_column: 0, padding: 24.0,
                StackPanel { name: "Pending", spacing: 12.0,
                    // A source-only comment.
                    TextBlock { name: "First", text: "First request" }
                    Button { name: "Second", content: "Review request", on_click: |_| handle() }
                }
            }
            Border { grid_column: 1, padding: 24.0,
                StackPanel { name: "Resolved", spacing: 12.0,
                    TextBlock { name: "Heading", text: "Resolved requests" }
                    TextBox { name: "Summary", text: "Summary" }
                }
            }
        }
    }
}
fn handle() {}
