// Hello, World! in Swift through the generated bindings of FerroUI (bindings/README.md): a window
// with a text and a button whose clicks change its text, the Swift version of hello_world.c.
//
//   make -C samples/CApi run-swift
//
// FERROUI_SMOKE_EXIT_MS=<n> closes the window after n milliseconds. The main thread of a Swift
// program is the main thread of the process, so this runs on macOS and Linux.

do {
    try runApp {
        let text = TextBlock()
        text.text = "Hello, World!"
        text.fontSize = 28

        var clicks = 0
        let button = Button()
        button.horizontalAlignment = .center
        button.content = "Click me"
        button.onClick { sender in
            clicks += 1
            sender.content = clicks == 1 ? "Clicked 1 time" : "Clicked \(clicks) times"
        }

        let panel = StackPanel()
        panel.horizontalAlignment = .center
        panel.verticalAlignment = .center
        panel.spacing = 12
        try panel.addChild(text).addChild(button)

        let window = Window()
        window.title = "Hello, World!"
        window.width = 400
        window.height = 240
        try window.addChild(panel)
        try window.show()

        // The window holds its tree and the platform holds the open window.
        for object in [FerroObject(text), FerroObject(button), FerroObject(panel), FerroObject(window)] {
            try object.release()
        }
    }
} catch {
    print("hello_world: \(error)")
}
