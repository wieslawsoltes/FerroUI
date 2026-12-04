"""Hello, World! in Python through the generated bindings of FerroUI (bindings/README.md): a window
with a text and a button whose clicks change its text, the Python version of hello_world.c.

    make -C samples/CApi run-python

FERROUI_SMOKE_EXIT_MS=<n> closes the window after n milliseconds.
"""

from ferroui import Button, HorizontalAlignment, StackPanel, TextBlock, VerticalAlignment, Window, run_app


def start():
    text = TextBlock()
    text.text = "Hello, World!"
    text.font_size = 28

    clicks = 0
    button = Button()
    button.horizontal_alignment = HorizontalAlignment.CENTER
    button.content = "Click me"

    def clicked(sender):
        nonlocal clicks
        clicks += 1
        sender.content = "Clicked 1 time" if clicks == 1 else f"Clicked {clicks} times"

    button.on_click(clicked)

    panel = StackPanel()
    panel.horizontal_alignment = HorizontalAlignment.CENTER
    panel.vertical_alignment = VerticalAlignment.CENTER
    panel.spacing = 12
    panel.add_child(text).add_child(button)

    window = Window()
    window.title = "Hello, World!"
    window.width = 400
    window.height = 240
    window.add_child(panel)
    window.show()

    # The window holds its tree and the platform holds the open window.
    for item in (text, button, panel, window):
        item.release()


if __name__ == "__main__":
    run_app(start)
